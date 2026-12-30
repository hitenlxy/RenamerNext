//! Places the application refuses to rename.

use std::path::{Path, PathBuf};

use rn_fs::fold_path;

#[derive(Debug, Clone, Default)]
pub struct Protection {
    /// Nothing at or below these may be renamed.
    trees: Vec<String>,
    /// These items themselves may not be renamed; their content may.
    exact: Vec<String>,
    /// Neither these nor any folder containing them may be renamed.
    anchors: Vec<String>,
}

fn is_within(path: &str, tree: &str) -> bool {
    path.strip_prefix(tree)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl Protection {
    /// Windows, installed programs and the standard folders of the profile.
    pub fn system() -> Protection {
        let mut protection = Protection::default();
        for name in [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
        ] {
            if let Some(path) = env_path(name) {
                protection.tree(&path);
                protection.anchor(&path);
            }
        }
        if let Some(path) = env_path("ProgramData") {
            protection.anchor(&path);
        }
        if let Some(profile) = env_path("USERPROFILE") {
            protection.anchor(&profile);
            for child in [
                "Desktop",
                "Documents",
                "Downloads",
                "Pictures",
                "Music",
                "Videos",
                "AppData",
                "AppData\\Local",
                "AppData\\Roaming",
                "OneDrive",
            ] {
                protection.exact.push(fold_path(&profile.join(child)));
            }
        }
        protection
    }

    pub fn tree(&mut self, path: &Path) {
        self.trees.push(fold_path(path));
    }

    pub fn anchor(&mut self, path: &Path) {
        self.anchors.push(fold_path(path));
    }

    pub fn forbids(&self, path: &Path) -> bool {
        self.forbids_folded(&fold_path(path))
    }

    /// `text` is the `fold_path` of a path.
    pub(crate) fn forbids_folded(&self, text: &str) -> bool {
        self.trees.iter().any(|tree| is_within(text, tree))
            || self.exact.iter().any(|exact| exact == text)
            || self.anchors.iter().any(|anchor| is_within(anchor, text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_and_anchors() {
        let mut protection = Protection::default();
        protection.tree(Path::new(r"C:\Windows"));
        protection.anchor(Path::new(r"C:\Users\me\app\data"));
        assert!(protection.forbids(Path::new(r"c:\windows\system32")));
        assert!(!protection.forbids(Path::new(r"C:\WindowsOld\a")));
        assert!(protection.forbids(Path::new(r"C:\Users\me")));
        assert!(protection.forbids(Path::new(r"C:\Users\me\app\data")));
        assert!(!protection.forbids(Path::new(r"C:\Users\me\other")));
    }

    #[test]
    fn system_folders_are_covered() {
        let protection = Protection::system();
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(protection.forbids(&Path::new(&windows).join("notepad.exe")));
        let profile = std::env::var("USERPROFILE").unwrap();
        assert!(protection.forbids(&Path::new(&profile).join("Documents")));
        assert!(!protection.forbids(&Path::new(&profile).join("Documents").join("x.txt")));
    }
}
