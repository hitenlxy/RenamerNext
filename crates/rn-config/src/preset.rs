//! Named rule lists stored as JSON.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use rn_core::{
    Action, Block, CompileError, CounterStyle, DateSource, ExtensionMode, Pipeline, Rule,
    TemplateError, parse_template,
};
use serde::{Deserialize, Serialize};

use crate::write_atomically;

const FORMAT: &str = "renamer-next-preset";
/// The newest version this program reads. 0.1.x wrote 1 and 0.2.x up to 2.
const VERSION: u32 = 3;
const MAX_BYTES: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    format: String,
    version: u32,
    pub name: String,
    /// What it is for, in the user's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub rules: Vec<Rule>,
}

impl Preset {
    fn check(&self) -> Result<(), PresetError> {
        if self.format != FORMAT || !(1..=VERSION).contains(&self.version) {
            return Err(PresetError::Invalid("unsupported format or version".into()));
        }
        match Pipeline::compile(&self.rules) {
            // Blanks are there to be filled in after loading.
            Ok(_)
            | Err(CompileError::Template {
                error: TemplateError::Unfilled(_),
                ..
            }) => Ok(()),
            Err(error) => Err(PresetError::Invalid(format!("rule {}", error.rule() + 1))),
        }
    }

    pub fn described(mut self, description: &str) -> Preset {
        self.description = description.trim().to_string();
        self
    }

    pub fn renamed(mut self, name: &str) -> Preset {
        self.name = name.trim().to_string();
        self
    }
    pub fn new(name: &str, rules: Vec<Rule>) -> Preset {
        Preset {
            format: FORMAT.to_string(),
            version: version_for(&rules),
            name: name.to_string(),
            description: String::new(),
            rules,
        }
    }
}

/// The oldest version that can express the rules, so that older programs can
/// open what they understand and refuse, not misread, the rest.
fn version_for(rules: &[Rule]) -> u32 {
    let since_3 = |rule: &Rule| match &rule.action {
        Action::Number { numbering, .. } => !numbering.is_plain(),
        Action::Template {
            template,
            numbering,
        } => !numbering.is_plain() || has_new_blocks(template),
        Action::AddText { text, .. } => has_new_blocks(text),
        _ => false,
    };
    let since_2 = |rule: &Rule| match &rule.action {
        Action::RemoveAffix { .. }
        | Action::Cut { .. }
        | Action::Brackets { .. }
        | Action::TrimDigits { .. }
        | Action::Separators { .. }
        | Action::PadNumbers { .. }
        | Action::Normalize { .. }
        | Action::Chinese { .. } => true,
        Action::Cleanup {
            remove_shortcut_suffix,
            remove_urls,
            collapse_separators,
            ..
        } => *remove_shortcut_suffix || *remove_urls || *collapse_separators,
        Action::Extension { mode, .. } => *mode == ExtensionMode::Unify,
        _ => false,
    };
    if rules.iter().any(since_3) {
        3
    } else if rules.iter().any(since_2) {
        2
    } else {
        1
    }
}

/// Whether a template uses tokens that 0.2 did not know.
fn has_new_blocks(template: &str) -> bool {
    parse_template(template).is_ok_and(|blocks| {
        blocks.iter().any(|block| match block {
            Block::Parent(level) => *level > 1,
            Block::Counter(counter) => counter.style != CounterStyle::Digits,
            Block::Date(source, _) => *source == DateSource::Taken,
            Block::Image(_) | Block::Blank { .. } => true,
            _ => false,
        })
    })
}

#[derive(Debug)]
pub enum PresetError {
    Io(io::Error),
    /// Not a preset, from a newer version, or with rules that do not compile.
    Invalid(String),
    Exists,
    BadName,
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PresetError::Io(error) => error.fmt(f),
            PresetError::Invalid(why) => f.write_str(why),
            PresetError::Exists => f.write_str("the name is taken"),
            PresetError::BadName => f.write_str("not a usable name"),
        }
    }
}

impl std::error::Error for PresetError {}
impl From<io::Error> for PresetError {
    fn from(error: io::Error) -> Self {
        PresetError::Io(error)
    }
}

/// Imported files are untrusted: size, format and every rule are checked.
pub fn read_preset(path: &Path) -> Result<Preset, PresetError> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(PresetError::Invalid("file is too large".into()));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let preset: Preset =
        serde_json::from_slice(bytes).map_err(|e| PresetError::Invalid(e.to_string()))?;
    preset.check()?;
    Ok(preset)
}

pub fn write_preset(path: &Path, preset: &Preset) -> Result<(), PresetError> {
    let json = serde_json::to_vec_pretty(preset).map_err(io::Error::from)?;
    write_atomically(path, &json)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Collection {
    format: String,
    version: u32,
    presets: Vec<Preset>,
}

const COLLECTION: &str = "renamer-next-recipes";
const MAX_COLLECTION_BYTES: u64 = 8 << 20;

/// Reads a file of one preset or of several.
pub fn read_collection(path: &Path) -> Result<Vec<Preset>, PresetError> {
    if let Ok(preset) = read_preset(path) {
        return Ok(vec![preset]);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_COLLECTION_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_COLLECTION_BYTES {
        return Err(PresetError::Invalid("file is too large".into()));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let collection: Collection =
        serde_json::from_slice(bytes).map_err(|e| PresetError::Invalid(e.to_string()))?;
    if collection.format != COLLECTION || collection.version != 1 {
        return Err(PresetError::Invalid("unsupported format or version".into()));
    }
    for preset in &collection.presets {
        preset.check()?;
    }
    Ok(collection.presets)
}

pub fn write_collection(path: &Path, presets: &[Preset]) -> Result<(), PresetError> {
    let collection = Collection {
        format: COLLECTION.to_string(),
        version: 1,
        presets: presets.to_vec(),
    };
    let json = serde_json::to_vec_pretty(&collection).map_err(io::Error::from)?;
    write_atomically(path, &json)?;
    Ok(())
}

fn folder(data: &Path) -> PathBuf {
    data.join("presets")
}

/// A preset name doubles as its file name, so it must be a valid one.
fn file_name(name: &str) -> Option<String> {
    let name = name.trim();
    let usable = !name.is_empty()
        && name.chars().count() <= 80
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c));
    // A suffix keeps names like "CON" from addressing a device.
    usable.then(|| format!("{name}.preset.json"))
}

pub fn save_preset(data: &Path, preset: &Preset, overwrite: bool) -> Result<(), PresetError> {
    let file = file_name(&preset.name).ok_or(PresetError::BadName)?;
    let folder = folder(data);
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(file);
    if !overwrite && path.exists() {
        return Err(PresetError::Exists);
    }
    write_preset(&path, preset)
}

/// Saves under the preset's name or, if that is taken or cannot be a file name,
/// one like it. Returns the name used.
pub fn save_as_new(data: &Path, preset: &Preset) -> Result<String, PresetError> {
    let mut wanted: String = preset
        .name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(70)
        .collect();
    wanted = wanted.trim_matches(['.', ' ']).to_string();
    if wanted.is_empty() {
        wanted = "recipe".into();
    }
    for number in 1..10_000 {
        let name = if number == 1 {
            wanted.clone()
        } else {
            format!("{wanted} ({number})")
        };
        let copy = Preset {
            name: name.clone(),
            ..preset.clone()
        };
        match save_preset(data, &copy, false) {
            Ok(()) => return Ok(name),
            Err(PresetError::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    Err(PresetError::Exists)
}

/// Takes a preset out of the list. Its file moves to a folder beside the
/// others, from where it can be brought back by hand.
pub fn retire_preset(data: &Path, name: &str) -> Result<(), PresetError> {
    let file = file_name(name).ok_or(PresetError::BadName)?;
    let from = folder(data).join(&file);
    let retired = folder(data).join("removed");
    std::fs::create_dir_all(&retired)?;
    let stem = file.trim_end_matches(".preset.json");
    for number in 1..10_000 {
        let to = if number == 1 {
            retired.join(&file)
        } else {
            retired.join(format!("{stem} ({number}).preset.json"))
        };
        if !to.exists() {
            std::fs::rename(&from, &to)?;
            return Ok(());
        }
    }
    Err(PresetError::Exists)
}

/// Saved presets sorted by name; files that do not validate are skipped.
pub fn list_presets(data: &Path) -> Vec<Preset> {
    let Ok(entries) = std::fs::read_dir(folder(data)) else {
        return Vec::new();
    };
    let mut presets: Vec<Preset> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(".preset.json"))
        .filter_map(|p| read_preset(&p).ok())
        .collect();
    presets.sort_by(|a, b| rn_fs::natural_cmp(&a.name, &b.name));
    presets
}

#[cfg(test)]
mod tests {
    use super::*;
    use rn_core::{Action, Existing, Numbering, Position};
    use rn_fs::testing::Sandbox;

    fn sample(name: &str) -> Preset {
        Preset::new(
            name,
            vec![Rule::new(Action::AddText {
                text: "{n:3}_".into(),
                position: Position::Start,
            })],
        )
    }

    #[test]
    fn save_list_and_refuse_overwrite() {
        let sandbox = Sandbox::new("presets");
        save_preset(sandbox.root(), &sample("旅行照片"), false).unwrap();
        save_preset(sandbox.root(), &sample("CON"), false).unwrap();
        assert!(matches!(
            save_preset(sandbox.root(), &sample("旅行照片"), false),
            Err(PresetError::Exists)
        ));
        save_preset(sandbox.root(), &sample("旅行照片"), true).unwrap();
        assert!(matches!(
            save_preset(sandbox.root(), &sample("..\\escape"), false),
            Err(PresetError::BadName)
        ));
        let names: Vec<String> = list_presets(sandbox.root())
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["CON", "旅行照片"]);
    }

    #[test]
    fn files_carry_the_oldest_version_that_can_hold_them() {
        let old = sample("a");
        let new = Preset::new(
            "b",
            vec![Rule::new(Action::Cleanup {
                trim: true,
                collapse_spaces: true,
                remove_copy_suffix: false,
                remove_shortcut_suffix: false,
                remove_urls: true,
                collapse_separators: false,
            })],
        );
        assert_eq!((old.version, new.version), (1, 2));
        let sandbox = Sandbox::new("presetversion");
        for preset in [old, new] {
            let path = sandbox.path("p.json");
            write_preset(&path, &preset).unwrap();
            assert_eq!(read_preset(&path).unwrap(), preset);
        }
    }

    #[test]
    fn templates_and_numbering_of_0_3_need_version_3() {
        let version = |action| Preset::new("p", vec![Rule::new(action)]).version;
        assert_eq!(version(Action::template("{parent}_{n:3}_{exif.date}")), 1);
        for new in ["{parent:2}", "{a}", "{taken}", "{image}", "{?案號=}"] {
            assert_eq!(version(Action::template(new)), 3, "{new}");
        }
        assert_eq!(
            version(Action::Template {
                template: "{n}".into(),
                numbering: Numbering {
                    existing: Existing::Continue,
                    ..Numbering::default()
                },
            }),
            3
        );
    }

    #[test]
    fn collections_and_names_in_use() {
        let sandbox = Sandbox::new("collection");
        let blank = Preset {
            description: "說明".into(),
            ..Preset::new(
                "標案/文件",
                vec![Rule::new(Action::template("{?案號=}_{n}"))],
            )
        };
        let path = sandbox.path("all.json");
        write_collection(&path, &[sample("旅行"), blank.clone()]).unwrap();
        let read = read_collection(&path).unwrap();
        assert_eq!(read, [sample("旅行"), blank]);
        let single = sandbox.path("one.json");
        write_preset(&single, &sample("旅行")).unwrap();
        assert_eq!(read_collection(&single).unwrap(), [sample("旅行")]);

        let save = |p| save_as_new(sandbox.root(), p).unwrap();
        assert_eq!(save(&read[0]), "旅行");
        assert_eq!(save(&read[0]), "旅行 (2)");
        assert_eq!(save(&read[1]), "標案_文件");
        assert_eq!(list_presets(sandbox.root()).len(), 3);

        // Removing keeps the file, even twice under one name.
        for _ in 0..2 {
            retire_preset(sandbox.root(), "旅行").unwrap();
            save(&read[0]);
        }
        let removed = std::fs::read_dir(sandbox.path("presets/removed")).unwrap();
        assert_eq!(removed.count(), 2);
        assert_eq!(list_presets(sandbox.root()).len(), 3);
    }

    #[test]
    fn rejects_foreign_and_broken_files() {
        let sandbox = Sandbox::new("badpreset");
        for content in [
            "nonsense",
            r#"{"format":"other","version":1,"name":"x","rules":[]}"#,
            r#"{"format":"renamer-next-preset","version":9,"name":"x","rules":[]}"#,
            r#"{"format":"renamer-next-preset","version":1,"name":"x",
               "rules":[{"action":{"type":"regex","pattern":"(","replacement":""}}]}"#,
        ] {
            let path = sandbox.file("p.json", content);
            assert!(
                matches!(read_preset(&path), Err(PresetError::Invalid(_))),
                "{content}"
            );
        }
    }
}
