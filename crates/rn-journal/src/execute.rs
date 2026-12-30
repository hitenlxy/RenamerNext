//! Performing a checked plan.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rn_fs::{fold_name, fold_path};
use rn_safety::RenameRequest;

use crate::FileSystem;
use crate::record::{JournalItem, Place, Record, Status, Writer, begin};
use crate::restore::{Problem, restore_items};

/// Errors that happen before anything has been renamed.
#[derive(Debug)]
pub enum ExecuteError {
    Nothing,
    /// The item is no longer what was previewed.
    SourceChanged(PathBuf),
    /// The journal could not be written, so no rename was attempted.
    Journal(io::Error),
}

#[derive(Debug)]
pub enum Outcome {
    Completed,
    /// Something failed or the user cancelled; every change was reverted.
    RolledBack {
        reason: String,
        cancelled: bool,
    },
    /// Something failed and some changes could not be reverted yet.
    NeedsRecovery {
        reason: String,
        problems: Vec<Problem>,
    },
}

#[derive(Debug)]
pub struct Report {
    pub journal: PathBuf,
    pub renamed: usize,
    pub outcome: Outcome,
}

fn depth(folder: &Path) -> usize {
    folder.components().count()
}

/// Turns requests into journal items, deepest first, and decides which items
/// must step aside to a temporary name.
fn prepare(requests: &[RenameRequest], tag: &str) -> Vec<JournalItem> {
    let mut items: Vec<JournalItem> = requests
        .iter()
        .map(|r| JournalItem {
            folder: r.folder.to_string_lossy().into_owned(),
            old: r.old_name.clone(),
            new: r.new_name.clone(),
            temporary: String::new(),
            via_temporary: false,
            depth: depth(&r.folder),
            fingerprint: r.fingerprint,
        })
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.depth));

    let slot =
        |item: &JournalItem, name: &str| (fold_path(Path::new(&item.folder)), fold_name(name));
    let sources: HashMap<(String, String), usize> = items
        .iter()
        .enumerate()
        .map(|(i, item)| (slot(item, &item.old), i))
        .collect();
    let occupied: HashSet<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let holder = *sources.get(&slot(item, &item.new))?;
            (holder != i).then_some(holder)
        })
        .collect();
    for (i, item) in items.iter_mut().enumerate() {
        item.temporary = format!(".rn~{tag}-{i}.tmp");
        item.via_temporary = occupied.contains(&i);
    }
    items
}

/// Confirms that `name` in `folder` is still the recorded file.
fn verify(fs: &dyn FileSystem, folder: &Path, name: &str, item: &JournalItem) -> bool {
    matches!(
        fs.probe(&folder.join(name)),
        Ok(Some(found)) if found.name == name && item.fingerprint.matches(&found.fingerprint)
    )
}

struct Run<'a> {
    fs: &'a dyn FileSystem,
    writer: Writer,
    done: usize,
    total: usize,
}

impl Run<'_> {
    fn step(
        &mut self,
        index: usize,
        item: &JournalItem,
        from: &str,
        to: (&str, Place),
    ) -> Result<(), String> {
        let folder = Path::new(&item.folder);
        if !verify(self.fs, folder, from, item) {
            return Err(format!(
                "{}: changed since preview",
                folder.join(from).display()
            ));
        }
        self.fs
            .rename(&folder.join(from), &folder.join(to.0))
            .map_err(|e| format!("{} → {}: {e}", folder.join(from).display(), to.0))?;
        self.writer
            .write(&Record::Moved {
                item: index,
                to: to.1,
            })
            .map_err(|e| format!("journal: {e}"))
    }

    fn all(
        &mut self,
        items: &[JournalItem],
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<(), (String, bool)> {
        let mut groups: BTreeMap<std::cmp::Reverse<usize>, Vec<usize>> = BTreeMap::new();
        for (i, item) in items.iter().enumerate() {
            groups
                .entry(std::cmp::Reverse(item.depth))
                .or_default()
                .push(i);
        }
        let stop = |cancel: &AtomicBool| {
            if cancel.load(Ordering::Relaxed) {
                Err(("cancelled".to_string(), true))
            } else {
                Ok(())
            }
        };
        let failed = |message| (message, false);
        for group in groups.values() {
            for &i in group.iter().filter(|&&i| items[i].via_temporary) {
                stop(cancel)?;
                let item = &items[i];
                self.step(i, item, &item.old, (&item.temporary, Place::Temporary))
                    .map_err(failed)?;
            }
            for &i in group {
                stop(cancel)?;
                let item = &items[i];
                let from = if item.via_temporary {
                    &item.temporary
                } else {
                    &item.old
                };
                self.step(i, item, from, (&item.new, Place::New))
                    .map_err(failed)?;
                self.done += 1;
                progress(self.done, self.total);
            }
        }
        Ok(())
    }
}

/// Performs `requests`. On any failure the completed renames are reverted.
pub fn execute(
    fs: &dyn FileSystem,
    journal_folder: &Path,
    requests: &[RenameRequest],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Report, ExecuteError> {
    if requests.is_empty() {
        return Err(ExecuteError::Nothing);
    }
    for request in requests {
        let path = request.folder.join(&request.old_name);
        let unchanged = matches!(
            fs.probe(&path),
            Ok(Some(found)) if found.name == request.old_name
                && request.fingerprint.matches(&found.fingerprint)
        );
        if !unchanged {
            return Err(ExecuteError::SourceChanged(path));
        }
    }

    let (mut writer, journal, id, created_ms) =
        Writer::create(journal_folder).map_err(ExecuteError::Journal)?;
    // The last two parts of the id (process and sequence) keep names short.
    let tag = id.split_once('-').map_or(id.as_str(), |(_, rest)| rest);
    let tag = format!("{:x}-{tag}", created_ms % 0x100_0000);
    let items = prepare(requests, &tag);
    begin(&mut writer, &id, created_ms, &items).map_err(ExecuteError::Journal)?;

    let mut run = Run {
        fs,
        writer,
        done: 0,
        total: items.len(),
    };
    let result = run.all(&items, cancel, progress);
    let mut writer = run.writer;
    let report = |renamed, outcome| {
        Ok(Report {
            journal: journal.clone(),
            renamed,
            outcome,
        })
    };
    match result {
        Ok(()) => {
            // If this write fails the batch reads as interrupted, which is safe.
            let _ = writer.status(Status::Committed);
            report(items.len(), Outcome::Completed)
        }
        Err((reason, cancelled)) => {
            let _ = writer.write(&Record::Error {
                message: reason.clone(),
            });
            let restored = restore_items(fs, &items, false, Some(&mut writer), &mut |_, _| {});
            if restored.problems.is_empty() {
                let _ = writer.status(Status::RolledBack);
                report(0, Outcome::RolledBack { reason, cancelled })
            } else {
                let _ = writer.status(Status::NeedsRecovery);
                report(
                    restored.problems.len(),
                    Outcome::NeedsRecovery {
                        reason,
                        problems: restored.problems,
                    },
                )
            }
        }
    }
}
