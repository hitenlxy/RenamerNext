//! Executing renames so that they can always be taken back.
//!
//! The whole plan is written to disk before the first change. Restoring never
//! trusts progress records: it looks at the disk and checks file identities, so
//! it works after an interruption at any point and can safely be repeated.

mod execute;
mod record;
mod restore;

use std::io;
use std::path::Path;

use rn_fs::Probe;

pub use execute::{ExecuteError, Outcome, Report, execute};
pub use record::{Journal, JournalItem, Status, Summary, list, load};
pub use restore::{Problem, ProblemKind, RestoreReport, preview_restore, restore};

/// The two operations execution needs, replaceable in tests to inject failures.
pub trait FileSystem {
    fn probe(&self, path: &Path) -> io::Result<Option<Probe>>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
}

/// The real file system.
pub struct Disk;

impl FileSystem for Disk {
    fn probe(&self, path: &Path) -> io::Result<Option<Probe>> {
        rn_fs::probe(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        rn_fs::rename_no_replace(from, to)
    }
}
