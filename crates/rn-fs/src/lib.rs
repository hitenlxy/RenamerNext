//! Windows file-system access. All path-taking Win32 calls live here.

pub mod metadata;
pub mod path;
mod places;
pub mod scan;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod win;

pub use metadata::read_metadata;
pub use path::{absolute, fold_name, fold_path, natural_cmp, verbatim_path};
pub use places::{KnownFolder, expand as expand_variables, known_folder, profile_folder};
pub use scan::{FileItem, ScanOptions, ScanOutcome, item_from_path, list_directory, scan_folder};
pub use win::{
    Access, Fingerprint, Probe, logical_drives, probe, rename_access, rename_no_replace,
    user_locale_name,
};
pub use win::{WorkArea, primary_work_area};
