//! Isolated folders for tests, always inside the workspace's `target` folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::path::verbatim_path;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    pub fn new(label: &str) -> Sandbox {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("crate lives in <workspace>/crates/<name>");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let root = workspace.join("target").join("test-sandbox").join(format!(
            "{label}-{}-{nanos}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("create sandbox");
        Sandbox { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        if relative.is_empty() {
            self.root.clone()
        } else {
            self.root.join(relative.replace('/', "\\"))
        }
    }

    fn real(&self, relative: &str) -> PathBuf {
        verbatim_path(&self.path(relative)).expect("sandbox path")
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        std::fs::create_dir_all(self.real(relative)).expect("create folder");
        self.path(relative)
    }

    /// Creates a file whose content is `content`, with any missing folders.
    pub fn file(&self, relative: &str, content: &str) -> PathBuf {
        if let Some((parent, _)) = relative.rsplit_once('/') {
            self.dir(parent);
        }
        std::fs::write(self.real(relative), content).expect("write file");
        self.path(relative)
    }

    pub fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.real(relative))
            .unwrap_or_else(|e| panic!("read {relative}: {e}"))
    }

    /// Names in a folder, exactly as stored, sorted.
    pub fn names(&self, relative: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.real(relative))
            .expect("list folder")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // Keep the folder for inspection when a test fails.
        if !std::thread::panicking()
            && let Ok(real) = verbatim_path(&self.root)
        {
            let _ = std::fs::remove_dir_all(real);
        }
    }
}
