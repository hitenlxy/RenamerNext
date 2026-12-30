use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::write_atomically;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "zh-TW")]
    ZhTw,
    #[serde(rename = "en")]
    En,
}

impl Default for Language {
    /// Chinese for any Chinese locale, English otherwise.
    fn default() -> Self {
        match rn_fs::user_locale_name() {
            Some(name) if name.to_ascii_lowercase().starts_with("zh") => Language::ZhTw,
            _ => Language::En,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Dark,
    #[default]
    Light,
    /// Whatever Windows is set to.
    System,
}

/// How the rules are presented. The list, the rules and the preview are the
/// same in all of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Suggestions and one-click tools.
    #[default]
    Smart,
    /// The five common rules of 0.1.1.
    Classic,
    /// Every kind of rule, and CSV.
    Advanced,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub mode: Mode,
    /// Size of the interface on top of the display scaling.
    pub zoom: f32,
    pub recursive: bool,
    pub include_files: bool,
    pub include_folders: bool,
    pub include_hidden: bool,
    /// Whether the folder tree on the left is shown.
    pub show_browser: bool,
    /// Whether the block editor above the list is shown.
    pub show_blocks: bool,
    pub tree_width: f32,
    pub rules_width: f32,
    /// The folder listed when the program was last used.
    pub last_folder: Option<PathBuf>,
    /// Folders listed before, latest first.
    pub recent_folders: Vec<PathBuf>,
    /// Folders the user wants at hand.
    pub favourite_folders: Vec<PathBuf>,
    /// Which layout wrote the file; absent in files from 0.1.0.
    pub layout: u32,
}

const LAYOUT: u32 = 2;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::default(),
            theme: Theme::default(),
            mode: Mode::default(),
            zoom: 1.0,
            recursive: false,
            include_files: true,
            include_folders: false,
            include_hidden: false,
            show_browser: true,
            show_blocks: false,
            tree_width: 220.0,
            rules_width: 310.0,
            last_folder: None,
            recent_folders: Vec::new(),
            favourite_folders: Vec::new(),
            layout: LAYOUT,
        }
    }
}

const FILE: &str = "settings.json";
const RECENT_FOLDERS: usize = 12;

fn same_folder(a: &Path, b: &Path) -> bool {
    rn_fs::fold_path(a) == rn_fs::fold_path(b)
}

impl Settings {
    /// Never fails: an unreadable file is kept aside and defaults are used.
    pub fn load(data: &Path) -> Settings {
        let path = data.join(FILE);
        let Ok(bytes) = std::fs::read(&path) else {
            return Settings::default();
        };
        let mut settings: Settings = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = std::fs::copy(&path, data.join("settings.invalid.json"));
            Settings::default()
        });
        // 0.1.0 wrote its dark default into every file. The new layout is
        // designed light; a theme chosen from now on is kept.
        let written = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default();
        if written.get("layout").is_none() {
            settings.theme = Theme::Light;
            settings.layout = LAYOUT;
        }
        // Whoever used the program before it had modes keeps what they know.
        if written.is_object() && written.get("mode").is_none() {
            settings.mode = Mode::Classic;
        }
        if !(0.5..=2.5).contains(&settings.zoom) {
            settings.zoom = 1.0;
        }
        settings
    }

    /// Remembers a folder as the one listed last.
    pub fn visited(&mut self, folder: &Path) {
        self.last_folder = Some(folder.to_path_buf());
        self.recent_folders.retain(|f| !same_folder(f, folder));
        self.recent_folders.insert(0, folder.to_path_buf());
        self.recent_folders.truncate(RECENT_FOLDERS);
    }

    pub fn is_favourite(&self, folder: &Path) -> bool {
        self.favourite_folders
            .iter()
            .any(|f| same_folder(f, folder))
    }

    pub fn toggle_favourite(&mut self, folder: &Path) {
        if self.is_favourite(folder) {
            self.favourite_folders.retain(|f| !same_folder(f, folder));
        } else {
            self.favourite_folders.push(folder.to_path_buf());
        }
    }

    pub fn save(&self, data: &Path) -> io::Result<()> {
        std::fs::create_dir_all(data)?;
        write_atomically(&data.join(FILE), &serde_json::to_vec_pretty(self)?)
    }
}

/// Where preferences, presets and journals live.
///
/// 1. `RENAMER_NEXT_DATA_DIR`, used by tests.
/// 2. `RenamerNext-data` beside the program, when `portable.txt` or that
///    folder is there (portable mode).
/// 3. `%APPDATA%\RenamerNext`.
pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("RENAMER_NEXT_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    if let Some(folder) = &beside {
        let portable = folder.join("RenamerNext-data");
        if folder.join("portable.txt").is_file() || portable.is_dir() {
            return portable;
        }
    }
    match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("RenamerNext"),
        None => beside.unwrap_or_default().join("RenamerNext-data"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rn_fs::testing::Sandbox;

    #[test]
    fn recent_and_favourite_folders() {
        let mut settings = Settings::default();
        for i in 0..20 {
            settings.visited(Path::new(&format!(r"C:\照片\{i}")));
        }
        settings.visited(Path::new(r"c:\照片\15"));
        assert_eq!(settings.recent_folders.len(), RECENT_FOLDERS);
        assert_eq!(settings.recent_folders[0], Path::new(r"c:\照片\15"));
        assert_eq!(settings.recent_folders[1], Path::new(r"C:\照片\19"));
        assert_eq!(settings.last_folder, Some(PathBuf::from(r"c:\照片\15")));

        settings.toggle_favourite(Path::new(r"C:\照片"));
        assert!(settings.is_favourite(Path::new(r"c:\照片")));
        settings.toggle_favourite(Path::new(r"c:\照片"));
        assert!(settings.favourite_folders.is_empty());
    }

    #[test]
    fn saved_settings_return_and_bad_files_are_kept() {
        let sandbox = Sandbox::new("settings");
        let settings = Settings {
            theme: Theme::Light,
            language: Language::En,
            recursive: true,
            ..Settings::default()
        };
        settings.save(sandbox.root()).unwrap();
        assert_eq!(Settings::load(sandbox.root()), settings);

        // A file from 0.1.0 has no layout number: the light theme applies once.
        sandbox.file("settings.json", r#"{"theme":"dark","recursive":true}"#);
        let upgraded = Settings::load(sandbox.root());
        assert_eq!((upgraded.theme, upgraded.recursive), (Theme::Light, true));
        assert_eq!(upgraded.mode, Mode::Classic, "keeps the layout they know");
        let chosen = Settings {
            theme: Theme::Dark,
            ..upgraded
        };
        chosen.save(sandbox.root()).unwrap();
        assert_eq!(Settings::load(sandbox.root()).theme, Theme::Dark);

        // 0.1.1 wrote a layout number but knew no modes.
        sandbox.file("settings.json", r#"{"theme":"dark","layout":2,"zoom":99}"#);
        let upgraded = Settings::load(sandbox.root());
        assert_eq!(
            (upgraded.theme, upgraded.mode),
            (Theme::Dark, Mode::Classic)
        );
        assert_eq!(upgraded.zoom, 1.0);
        assert_eq!(Settings::load(&sandbox.path("new")).mode, Mode::Smart);

        sandbox.file("settings.json", "{ not json");
        assert_eq!(Settings::load(sandbox.root()), Settings::default());
        assert_eq!(sandbox.read("settings.invalid.json"), "{ not json");
    }
}
