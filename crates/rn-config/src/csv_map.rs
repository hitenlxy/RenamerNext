//! CSV tables of old and new names.

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::Path;

use rn_fs::{fold_name, fold_path};

use crate::write_atomically;

const BOM: &[u8] = b"\xEF\xBB\xBF";
const MAX_BYTES: u64 = 64 << 20;

const ORIGINAL_HEADERS: &[&str] = &[
    "original_name",
    "original",
    "old_name",
    "old",
    "原始名稱",
    "原檔名",
];
const NEW_HEADERS: &[&str] = &["new_name", "new", "新名稱", "新檔名"];
const FOLDER_HEADERS: &[&str] = &["folder", "資料夾"];

#[derive(Debug)]
pub enum CsvError {
    Io(io::Error),
    /// Excel users need "CSV UTF-8".
    NotUtf8,
    /// Line number of a row without both an original and a new name.
    BadRow(u64),
    /// Line number of a row contradicting an earlier one.
    Conflict(u64),
    Empty,
}

impl From<io::Error> for CsvError {
    fn from(error: io::Error) -> Self {
        CsvError::Io(error)
    }
}

/// Excel runs cells starting with these as formulas.
fn starts_formula(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

fn guard(text: &str) -> String {
    if starts_formula(text) {
        format!("'{text}")
    } else {
        text.to_string()
    }
}

fn unguard(text: &str) -> &str {
    match text.strip_prefix('\'') {
        Some(rest) if starts_formula(rest) => rest,
        _ => text,
    }
}

/// New names looked up by folder and original name, or by name alone.
#[derive(Debug, Default)]
pub struct CsvMapping {
    rows: Vec<String>,
    by_path: HashMap<(String, String), usize>,
    by_name: HashMap<String, usize>,
}

impl CsvMapping {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row index and new name for an item, if the table mentions it.
    pub fn lookup(&self, folder: &Path, name: &str) -> Option<(usize, &str)> {
        let name = fold_name(name);
        let index = self
            .by_path
            .get(&(fold_path(folder), name.clone()))
            .or_else(|| self.by_name.get(&name))?;
        Some((*index, self.rows[*index].as_str()))
    }

    /// Accepts a header row naming the columns, or two columns without header.
    pub fn parse(bytes: &[u8]) -> Result<CsvMapping, CsvError> {
        let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
        let text = std::str::from_utf8(bytes).map_err(|_| CsvError::NotUtf8)?;
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes());
        let mut mapping = CsvMapping::default();
        // Columns: folder, original name, new name.
        let mut columns: (Option<usize>, usize, usize) = (None, 0, 1);
        let mut has_header = false;
        for (number, record) in reader.records().enumerate() {
            let line = number as u64 + 1;
            let record = record.map_err(|_| CsvError::BadRow(line))?;
            if number == 0 {
                let find = |names: &[&str]| {
                    record
                        .iter()
                        .position(|f| names.contains(&f.trim().to_lowercase().as_str()))
                };
                if let (Some(original), Some(new)) = (find(ORIGINAL_HEADERS), find(NEW_HEADERS)) {
                    columns = (find(FOLDER_HEADERS), original, new);
                    has_header = true;
                    continue;
                }
            }
            if record.iter().all(|f| f.is_empty()) {
                continue;
            }
            if !has_header && record.len() != 2 {
                return Err(CsvError::BadRow(line));
            }
            let field = |i: usize| record.get(i).map(unguard);
            let original = field(columns.1)
                .filter(|f| !f.is_empty())
                .ok_or(CsvError::BadRow(line))?;
            // An empty new name means "leave this one alone".
            let new = field(columns.2).ok_or(CsvError::BadRow(line))?;
            if new.is_empty() {
                continue;
            }
            let folder = columns.0.and_then(field).filter(|f| !f.is_empty());
            let index = mapping.rows.len();
            let existing = match folder {
                Some(folder) => mapping
                    .by_path
                    .insert((fold_path(Path::new(folder)), fold_name(original)), index),
                None => mapping.by_name.insert(fold_name(original), index),
            };
            if existing.is_some_and(|i| mapping.rows[i] != new) {
                return Err(CsvError::Conflict(line));
            }
            mapping.rows.push(new.to_string());
        }
        if mapping.is_empty() {
            return Err(CsvError::Empty);
        }
        Ok(mapping)
    }

    pub fn read(path: &Path) -> Result<CsvMapping, CsvError> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)?;
        CsvMapping::parse(&bytes)
    }
}

pub struct CsvRecord {
    pub folder: String,
    pub original: String,
    pub new: String,
    pub status: String,
}

fn render(records: &[CsvRecord]) -> io::Result<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(BOM.to_vec());
    writer.write_record(["folder", "original_name", "new_name", "status"])?;
    for record in records {
        writer.write_record([
            guard(&record.folder),
            guard(&record.original),
            guard(&record.new),
            guard(&record.status),
        ])?;
    }
    writer
        .into_inner()
        .map_err(|e| io::Error::other(e.to_string()))
}

/// UTF-8 with a byte-order mark, which Excel needs to show Chinese correctly.
pub fn write_csv(path: &Path, records: &[CsvRecord]) -> io::Result<()> {
    write_atomically(path, &render(records)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headerless_and_header_forms() {
        let mapping = CsvMapping::parse("舊.txt,新.txt\n\"a,b.txt\",c.txt\n".as_bytes()).unwrap();
        let folder = Path::new(r"C:\x");
        assert_eq!(mapping.lookup(folder, "舊.txt").unwrap().1, "新.txt");
        assert_eq!(mapping.lookup(folder, "A,B.TXT").unwrap().1, "c.txt");
        assert!(mapping.lookup(folder, "other").is_none());

        let text = "\u{FEFF}新名稱,資料夾,原始名稱\nb,C:\\one,a\nz,C:\\two,a\n,C:\\one,skip\n";
        let mapping = CsvMapping::parse(text.as_bytes()).unwrap();
        assert_eq!(mapping.len(), 2);
        assert_eq!(mapping.lookup(Path::new(r"c:\ONE"), "a").unwrap().1, "b");
        assert_eq!(mapping.lookup(Path::new(r"C:\two"), "a").unwrap().1, "z");
        assert!(mapping.lookup(Path::new(r"C:\three"), "a").is_none());
    }

    #[test]
    fn rejects_bad_tables() {
        assert!(matches!(
            CsvMapping::parse(b"a,b\nc\n"),
            Err(CsvError::BadRow(2))
        ));
        assert!(matches!(
            CsvMapping::parse(b"a,b\nA,c\n"),
            Err(CsvError::Conflict(2))
        ));
        assert!(matches!(CsvMapping::parse(b""), Err(CsvError::Empty)));
        // "中" in Big5.
        assert!(matches!(
            CsvMapping::parse(b"\xA4\xA4,b\n"),
            Err(CsvError::NotUtf8)
        ));
    }

    #[test]
    fn export_round_trips_and_disarms_formulas() {
        let records = [CsvRecord {
            folder: r"C:\x".into(),
            original: "=cmd.txt".into(),
            new: "-1, 2.txt".into(),
            status: "ok".into(),
        }];
        let bytes = render(&records).unwrap();
        assert!(bytes.starts_with(BOM));
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("'=cmd.txt") && text.contains("\"'-1, 2.txt\""));
        let mapping = CsvMapping::parse(&bytes).unwrap();
        assert_eq!(
            mapping.lookup(Path::new(r"C:\x"), "=cmd.txt").unwrap().1,
            "-1, 2.txt"
        );
    }
}
