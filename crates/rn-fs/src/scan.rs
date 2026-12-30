//! Collecting the items to rename.

use std::ffi::OsString;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::path::{absolute, natural_cmp, verbatim_path};

const ATTRIBUTE_READONLY: u32 = 0x1;
const ATTRIBUTE_HIDDEN: u32 = 0x2;
const ATTRIBUTE_SYSTEM: u32 = 0x4;
const ATTRIBUTE_OFFLINE: u32 = 0x1000;
const ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Hard limit that keeps a mistaken "add drive" from exhausting memory.
pub const MAX_ITEMS: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileItem {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Symbolic link or junction. The link itself is renamed, never its target.
    pub is_link: bool,
    pub attributes: u32,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    /// False when the path holds invalid UTF-16 and cannot be handled safely.
    pub unicode_ok: bool,
}

impl FileItem {
    fn new(path: PathBuf, name: OsString, data: &std::fs::Metadata) -> Self {
        let unicode_ok = path.to_str().is_some() && name.to_str().is_some();
        let is_link = data.file_type().is_symlink();
        const ATTRIBUTE_DIRECTORY: u32 = 0x10;
        FileItem {
            name: name.to_string_lossy().into_owned(),
            is_dir: data.file_attributes() & ATTRIBUTE_DIRECTORY != 0,
            is_link,
            attributes: data.file_attributes(),
            size: data.len(),
            modified: data.modified().ok(),
            created: data.created().ok(),
            unicode_ok,
            path,
        }
    }

    pub fn parent(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }

    /// Names of the folders above it, nearest first, without the drive.
    pub fn parent_names(&self) -> Vec<String> {
        self.parent()
            .ancestors()
            .filter_map(|folder| folder.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    pub fn is_read_only(&self) -> bool {
        self.attributes & ATTRIBUTE_READONLY != 0
    }

    pub fn is_hidden(&self) -> bool {
        self.attributes & (ATTRIBUTE_HIDDEN | ATTRIBUTE_SYSTEM) != 0
    }

    /// Content lives in the cloud; reading it would download it.
    pub fn is_cloud_only(&self) -> bool {
        self.attributes
            & (ATTRIBUTE_OFFLINE | ATTRIBUTE_RECALL_ON_OPEN | ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanOptions {
    pub recursive: bool,
    pub files: bool,
    pub folders: bool,
    pub hidden: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            recursive: false,
            files: true,
            folders: false,
            hidden: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct ScanOutcome {
    pub items: Vec<FileItem>,
    /// Folders that could not be read.
    pub errors: Vec<(PathBuf, String)>,
    pub cancelled: bool,
    pub truncated: bool,
}

/// Describes a single path, for example one dropped on the window.
pub fn item_from_path(path: &Path) -> io::Result<FileItem> {
    let path = absolute(path)?;
    let data = std::fs::symlink_metadata(verbatim_path(&path)?)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a drive cannot be renamed"))?
        .to_os_string();
    Ok(FileItem::new(path, name, &data))
}

/// Immediate children of `folder`: folders first, then files, in natural order.
pub fn list_directory(folder: &Path) -> io::Result<Vec<FileItem>> {
    let folder = absolute(folder)?;
    let mut items = Vec::new();
    for entry in std::fs::read_dir(verbatim_path(&folder)?)? {
        let entry = entry?;
        let name = entry.file_name();
        // On Windows this comes from the directory listing itself, so it
        // neither follows links nor re-parses the name.
        let data = entry.metadata()?;
        items.push(FileItem::new(folder.join(&name), name, &data));
    }
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(items)
}

/// Collects the content of `root`. The root itself is not included, and links
/// are never descended into.
pub fn scan_folder(
    root: &Path,
    options: ScanOptions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize),
) -> ScanOutcome {
    let mut outcome = ScanOutcome::default();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        let children = match list_directory(&folder) {
            Ok(children) => children,
            Err(error) => {
                outcome.errors.push((folder, error.to_string()));
                continue;
            }
        };
        let mut subfolders = Vec::new();
        for item in children {
            if item.is_hidden() && !options.hidden {
                continue;
            }
            if options.recursive && item.is_dir && !item.is_link {
                subfolders.push(item.path.clone());
            }
            let wanted = if item.is_dir {
                options.folders
            } else {
                options.files
            };
            if wanted {
                if outcome.items.len() >= MAX_ITEMS {
                    outcome.truncated = true;
                    return outcome;
                }
                outcome.items.push(item);
            }
        }
        // Reverse so that the stack visits subfolders in natural order.
        pending.extend(subfolders.into_iter().rev());
        progress(outcome.items.len());
    }
    outcome
}
