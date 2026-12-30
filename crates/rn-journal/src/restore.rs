//! Putting every item of a batch back under its original name.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use rn_fs::{fold_name, fold_path};

use crate::FileSystem;
use crate::record::{Journal, JournalItem, Place, Record, Status, Writer, load};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// Not found under any of the names the batch used.
    Missing,
    /// A different file now has the expected name.
    Replaced,
    /// Something else has taken the original name.
    Occupied,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where the item is now, or where it was expected.
    pub path: PathBuf,
    pub original_name: String,
    pub kind: ProblemKind,
}

#[derive(Debug, Default)]
pub struct RestoreReport {
    /// Items put back, or in a preview, items that can be put back.
    pub restored: usize,
    pub already_original: usize,
    pub problems: Vec<Problem>,
    /// Filled in by a preview only: each item that can be put back, as its
    /// current path and the name it will get.
    pub planned: Vec<(PathBuf, String)>,
}

/// Renamed folders, so that the content below them can be found.
#[derive(Default)]
struct Moved(HashMap<String, String>);

impl Moved {
    fn current_folder(&self, original: &Path) -> PathBuf {
        let mut walked = PathBuf::new();
        let mut current = PathBuf::new();
        for component in original.components() {
            walked.push(component);
            match self.0.get(&fold_path(&walked)) {
                Some(name) => current.push(name),
                None => current.push(component),
            }
        }
        current
    }

    fn note(&mut self, item: &JournalItem, name: &str) {
        if !item.fingerprint.is_dir {
            return;
        }
        let key = fold_path(&Path::new(&item.folder).join(&item.old));
        if name == item.old {
            self.0.remove(&key);
        } else {
            self.0.insert(key, name.to_string());
        }
    }
}

struct Located<'a> {
    index: usize,
    item: &'a JournalItem,
    folder: PathBuf,
    place: Place,
}

impl Located<'_> {
    fn name(&self) -> &str {
        match self.place {
            Place::Old => &self.item.old,
            Place::Temporary => &self.item.temporary,
            Place::New => &self.item.new,
        }
    }

    fn problem(&self, kind: ProblemKind) -> Problem {
        Problem {
            path: self.folder.join(self.name()),
            original_name: self.item.old.clone(),
            kind,
        }
    }
}

/// Finds which of its three names the item currently has.
fn locate(
    fs: &dyn FileSystem,
    folder: &Path,
    item: &JournalItem,
    force: bool,
) -> Result<Place, ProblemKind> {
    let failed = |e: io::Error| ProblemKind::Failed(e.to_string());
    let mut replaced = false;
    let mut unverified_new = false;
    for (name, place) in [
        (&item.old, Place::Old),
        (&item.new, Place::New),
        (&item.temporary, Place::Temporary),
    ] {
        let Some(found) = fs.probe(&folder.join(name)).map_err(failed)? else {
            continue;
        };
        if found.name != *name {
            continue;
        }
        if item.fingerprint.matches(&found.fingerprint) {
            return Ok(place);
        }
        if place == Place::New && found.fingerprint.is_dir == item.fingerprint.is_dir {
            unverified_new = true;
        }
        replaced |= place != Place::Old;
    }
    // The user may accept a file re-saved by another program under the new name.
    if force && unverified_new {
        return Ok(Place::New);
    }
    Err(if replaced {
        ProblemKind::Replaced
    } else {
        ProblemKind::Missing
    })
}

/// Drops the candidates whose original name will not be free, until stable.
fn keep_movable(
    fs: &dyn FileSystem,
    candidates: &mut Vec<Located<'_>>,
    report: &mut RestoreReport,
) {
    loop {
        let leaving: HashMap<(String, String), usize> = candidates
            .iter()
            .map(|c| ((fold_path(&c.folder), fold_name(c.name())), c.index))
            .collect();
        let mut claimed = HashSet::new();
        let mut blocked = HashSet::new();
        for c in candidates.iter() {
            let slot = (fold_path(&c.folder), fold_name(&c.item.old));
            let free = match fs.probe(&c.folder.join(&c.item.old)) {
                Ok(None) => true,
                Ok(Some(_)) => leaving.contains_key(&slot),
                Err(_) => false,
            };
            if !free || !claimed.insert(slot) {
                blocked.insert(c.index);
            }
        }
        if blocked.is_empty() {
            return;
        }
        candidates.retain(|c| {
            let keep = !blocked.contains(&c.index);
            if !keep {
                report.problems.push(c.problem(ProblemKind::Occupied));
            }
            keep
        });
    }
}

struct Mover<'a, 'w> {
    fs: &'a dyn FileSystem,
    writer: &'w mut Writer,
}

impl Mover<'_, '_> {
    fn go(&mut self, located: &mut Located<'_>, to: Place) -> io::Result<()> {
        let target = match to {
            Place::Old => &located.item.old,
            Place::Temporary => &located.item.temporary,
            Place::New => &located.item.new,
        };
        self.fs.rename(
            &located.folder.join(located.name()),
            &located.folder.join(target),
        )?;
        located.place = to;
        // Progress records are informative only; restoring re-reads the disk.
        let _ = self.writer.write(&Record::Moved {
            item: located.index,
            to,
        });
        Ok(())
    }
}

/// `writer` is `None` for a preview, which changes nothing.
pub(crate) fn restore_items(
    fs: &dyn FileSystem,
    items: &[JournalItem],
    force: bool,
    mut writer: Option<&mut Writer>,
    progress: &mut dyn FnMut(usize, usize),
) -> RestoreReport {
    let mut report = RestoreReport::default();
    let mut moved = Moved::default();
    // Shallow folders first: restoring them fixes the paths of their content.
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        groups.entry(item.depth).or_default().push(i);
    }
    let mut seen = 0;

    for group in groups.values() {
        let mut candidates = Vec::new();
        for &index in group {
            let item = &items[index];
            let folder = moved.current_folder(Path::new(&item.folder));
            match locate(fs, &folder, item, force) {
                Ok(place) => {
                    let located = Located {
                        index,
                        item,
                        folder,
                        place,
                    };
                    moved.note(item, located.name());
                    if place == Place::Old {
                        report.already_original += 1;
                    } else {
                        candidates.push(located);
                    }
                }
                Err(kind) => report.problems.push(Problem {
                    path: folder.join(&item.new),
                    original_name: item.old.clone(),
                    kind,
                }),
            }
        }
        let blocked_before = report.problems.len();
        keep_movable(fs, &mut candidates, &mut report);

        let Some(writer) = writer.as_deref_mut() else {
            report.restored += candidates.len();
            report.planned.extend(
                candidates
                    .iter()
                    .map(|c| (c.folder.join(c.name()), c.item.old.clone())),
            );
            continue;
        };
        let mut mover = Mover { fs, writer };

        // Step aside whatever stands on another candidate's original name.
        let wanted: HashSet<(String, String)> = candidates
            .iter()
            .map(|c| (fold_path(&c.folder), fold_name(&c.item.old)))
            .collect();
        for c in &mut candidates {
            let occupies = fold_name(c.name()) != fold_name(&c.item.old)
                && wanted.contains(&(fold_path(&c.folder), fold_name(c.name())));
            if c.place == Place::New && occupies {
                // A failure here surfaces below, when the name is still taken.
                let _ = mover.go(c, Place::Temporary);
            }
        }
        for c in &mut candidates {
            match mover.go(c, Place::Old) {
                Ok(()) => report.restored += 1,
                Err(e) => {
                    report
                        .problems
                        .push(c.problem(ProblemKind::Failed(e.to_string())));
                }
            }
            moved.note(c.item, c.name());
            seen += 1;
            progress(seen, items.len());
        }

        // Never leave a temporary name behind if the new name is free.
        let stranded: Vec<PathBuf> = report.problems[blocked_before..]
            .iter()
            .map(|p| p.path.clone())
            .collect();
        for path in stranded {
            let found = group.iter().copied().find(|&i| {
                let item = &items[i];
                path.file_name().and_then(|n| n.to_str()) == Some(item.temporary.as_str())
            });
            let (Some(index), Some(folder)) = (found, path.parent()) else {
                continue;
            };
            let item = &items[index];
            let mut located = Located {
                index,
                item,
                folder: folder.to_path_buf(),
                place: Place::Temporary,
            };
            if mover.go(&mut located, Place::New).is_ok() {
                moved.note(item, &item.new);
                for problem in &mut report.problems {
                    if problem.path == path {
                        problem.path = folder.join(&item.new);
                    }
                }
            }
        }
    }
    report
}

/// What `restore` would do, without changing anything.
pub fn preview_restore(fs: &dyn FileSystem, journal: &Journal, force: bool) -> RestoreReport {
    restore_items(fs, &journal.items, force, None, &mut |_, _| {})
}

/// Reverts a batch: the undo of a finished one or the recovery of a broken one.
/// `force` accepts items whose identity can no longer be confirmed but which
/// still carry the new name.
pub fn restore(
    fs: &dyn FileSystem,
    journal_path: &Path,
    force: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<RestoreReport> {
    // Opening for writing first keeps two instances from restoring at once.
    let mut writer = Writer::reopen(journal_path)?;
    let journal = load(journal_path)?;
    if !journal.status.can_restore() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "this batch has nothing to restore",
        ));
    }
    writer.status(Status::UndoInterrupted)?;
    let report = restore_items(fs, &journal.items, force, Some(&mut writer), progress);
    let status = if !report.problems.is_empty() {
        Status::PartlyUndone
    } else if journal.status == Status::Committed || journal.status == Status::PartlyUndone {
        Status::Undone
    } else {
        Status::RolledBack
    };
    writer.status(status)?;
    Ok(report)
}
