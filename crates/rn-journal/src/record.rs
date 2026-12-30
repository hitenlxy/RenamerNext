//! The journal file: one JSON object per line.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rn_fs::{Fingerprint, verbatim_path};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
const EXTENSION: &str = "jsonl";
/// While a journal is being written, others may only read it.
const SHARE_READ: u32 = 0x1;
const SHARING_VIOLATION: i32 = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalItem {
    /// Folder as it was named before the batch.
    pub folder: String,
    pub old: String,
    pub new: String,
    /// Name used while another item still occupies `new`.
    pub temporary: String,
    pub via_temporary: bool,
    pub depth: usize,
    pub fingerprint: Fingerprint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Old,
    Temporary,
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Written but the batch never began. Nothing was renamed.
    NotStarted,
    /// The application stopped while renaming.
    Interrupted,
    Committed,
    RolledBack,
    NeedsRecovery,
    UndoInterrupted,
    Undone,
    PartlyUndone,
}

impl Status {
    /// The batch was cut short or could not be reverted: ask the user to recover.
    pub fn is_unfinished(self) -> bool {
        matches!(
            self,
            Status::Interrupted | Status::NeedsRecovery | Status::UndoInterrupted
        )
    }

    pub fn can_restore(self) -> bool {
        self.is_unfinished() || matches!(self, Status::Committed | Status::PartlyUndone)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case")]
pub(crate) enum Record {
    Header {
        version: u32,
        id: String,
        created_ms: u64,
        count: usize,
    },
    Item(JournalItem),
    /// Every item has been recorded; renaming may begin.
    Ready,
    Moved {
        item: usize,
        to: Place,
    },
    Error {
        message: String,
    },
    Status {
        status: Status,
    },
}

#[derive(Debug, Clone)]
pub struct Journal {
    pub path: PathBuf,
    pub id: String,
    pub created_ms: u64,
    pub items: Vec<JournalItem>,
    pub status: Status,
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub path: PathBuf,
    pub id: String,
    pub created_ms: u64,
    pub count: usize,
    pub status: Status,
    /// Another running instance is writing it right now.
    pub in_use: bool,
    /// First rename, for display.
    pub example: Option<(String, String, String)>,
}

pub(crate) struct Writer {
    file: File,
}

fn real(path: &Path) -> io::Result<PathBuf> {
    verbatim_path(&rn_fs::absolute(path)?)
}

impl Writer {
    /// Creates a new journal and returns its identifier.
    pub(crate) fn create(folder: &Path) -> io::Result<(Writer, PathBuf, String, u64)> {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        std::fs::create_dir_all(real(folder)?)?;
        let created_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        loop {
            let id = format!(
                "{created_ms:013}-{:x}-{:x}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = folder.join(format!("{id}.{EXTENSION}"));
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(SHARE_READ)
                .open(real(&path)?);
            match file {
                Ok(file) => return Ok((Writer { file }, path, id, created_ms)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    /// Reopens a journal to record an undo. Fails while another instance has it.
    pub(crate) fn reopen(path: &Path) -> io::Result<Writer> {
        let mut file = OpenOptions::new()
            .append(true)
            .share_mode(SHARE_READ)
            .open(real(path)?)?;
        // A crash may have left half a line; keep new records on their own.
        file.write_all(b"\n")?;
        Ok(Writer { file })
    }

    /// Hands one whole line to the operating system.
    pub(crate) fn write(&mut self, record: &Record) -> io::Result<()> {
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        self.file.write_all(&line)
    }

    pub(crate) fn sync(&mut self) -> io::Result<()> {
        self.file.sync_all()
    }

    pub(crate) fn status(&mut self, status: Status) -> io::Result<()> {
        self.write(&Record::Status { status })?;
        self.sync()
    }
}

pub(crate) fn begin(
    writer: &mut Writer,
    id: &str,
    created_ms: u64,
    items: &[JournalItem],
) -> io::Result<()> {
    let mut buffer = Vec::new();
    let mut push = |record: &Record| -> io::Result<()> {
        serde_json::to_writer(&mut buffer, record)?;
        buffer.push(b'\n');
        Ok(())
    };
    push(&Record::Header {
        version: VERSION,
        id: id.to_string(),
        created_ms,
        count: items.len(),
    })?;
    for item in items {
        push(&Record::Item(item.clone()))?;
    }
    push(&Record::Ready)?;
    writer.file.write_all(&buffer)?;
    writer.sync()
}

/// A name in a journal must be a single path component.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/', ':'])
}

pub fn load(path: &Path) -> io::Result<Journal> {
    let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidData, message.to_string());
    let bytes = std::fs::read(real(path)?)?;
    let mut header = None;
    let mut items = Vec::new();
    let mut ready = false;
    let mut status = None;
    for line in bytes.split(|b| *b == b'\n') {
        // A torn last line after a crash is expected and ignored.
        let Ok(record) = serde_json::from_slice::<Record>(line) else {
            continue;
        };
        match record {
            Record::Header {
                version,
                id,
                created_ms,
                count,
            } => {
                if version != VERSION {
                    return Err(invalid("unsupported journal version"));
                }
                header = Some((id, created_ms, count));
            }
            Record::Item(item) => {
                if !(is_plain_name(&item.old)
                    && is_plain_name(&item.new)
                    && is_plain_name(&item.temporary))
                {
                    return Err(invalid("journal holds an invalid name"));
                }
                items.push(item);
            }
            Record::Ready => ready = true,
            Record::Status { status: s } => status = Some(s),
            Record::Moved { .. } | Record::Error { .. } => {}
        }
    }
    let (id, created_ms, count) = header.ok_or_else(|| invalid("not a journal"))?;
    if ready && items.len() != count {
        return Err(invalid("journal is incomplete"));
    }
    let status = match status {
        _ if !ready => Status::NotStarted,
        None => Status::Interrupted,
        // "Started undoing" is only ever the last record if undo was cut short.
        Some(status) => status,
    };
    Ok(Journal {
        path: path.to_path_buf(),
        id,
        created_ms,
        items,
        status,
    })
}

fn is_in_use(path: &Path) -> bool {
    let Ok(path) = real(path) else { return false };
    matches!(
        OpenOptions::new().append(true).open(path),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION)
    )
}

/// Every readable journal, newest first.
pub fn list(folder: &Path) -> io::Result<Vec<Summary>> {
    let entries = match std::fs::read_dir(real(folder)?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut summaries = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        let path = folder.join(&name);
        if path.extension().and_then(|e| e.to_str()) != Some(EXTENSION) {
            continue;
        }
        let Ok(journal) = load(&path) else { continue };
        summaries.push(Summary {
            in_use: is_in_use(&path),
            path,
            id: journal.id,
            created_ms: journal.created_ms,
            count: journal.items.len(),
            status: journal.status,
            example: journal
                .items
                .first()
                .map(|i| (i.folder.clone(), i.old.clone(), i.new.clone())),
        });
    }
    summaries.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(summaries)
}
