//! Building and checking a rename plan.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rn_core::{ApplyError, split_name};
use rn_fs::{
    Access, FileItem, Fingerprint, fold_name, fold_path, probe, rename_access, verbatim_path,
};

use crate::{Issue, Protection, Severity, validate_name};

/// A name the rules suggest for an item the user selected.
pub struct Proposal {
    pub item: FileItem,
    pub new_name: Result<String, ApplyError>,
}

#[derive(Debug, Clone)]
pub struct PlanEntry {
    pub item: FileItem,
    pub new_name: String,
    pub issues: Vec<Issue>,
    fingerprint: Option<Fingerprint>,
}

impl PlanEntry {
    pub fn changed(&self) -> bool {
        self.new_name != self.item.name
    }

    pub fn severity(&self) -> Option<Severity> {
        self.issues.iter().map(Issue::severity).max()
    }

    fn has_error(&self) -> bool {
        self.severity() == Some(Severity::Error)
    }

    fn add(&mut self, issue: Issue) {
        if !self.issues.contains(&issue) {
            self.issues.push(issue);
        }
    }
}

/// One rename that passed every check.
#[derive(Debug, Clone)]
pub struct RenameRequest {
    pub folder: PathBuf,
    pub old_name: String,
    pub new_name: String,
    pub fingerprint: Fingerprint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Fast enough to run while the user types.
    Preview,
    /// Also records file identities and tests access. Required to execute.
    Full,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub entries: Vec<PlanEntry>,
    check: Check,
}

impl Plan {
    pub fn changes(&self) -> usize {
        self.entries.iter().filter(|e| e.changed()).count()
    }

    pub fn errors(&self) -> usize {
        self.entries.iter().filter(|e| e.has_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.severity() == Some(Severity::Warning))
            .count()
    }

    /// The renames to perform. `None` if the plan has any error, has nothing to
    /// do, or was only checked for preview.
    pub fn requests(&self) -> Option<Vec<RenameRequest>> {
        if self.check != Check::Full || self.errors() > 0 || self.changes() == 0 {
            return None;
        }
        self.entries
            .iter()
            .filter(|e| e.changed())
            .map(|e| {
                Some(RenameRequest {
                    folder: e.item.parent().to_path_buf(),
                    old_name: e.item.name.clone(),
                    new_name: e.new_name.clone(),
                    fingerprint: e.fingerprint?,
                })
            })
            .collect()
    }
}

/// Folder number and folded name: what must be unique on a Windows volume.
type Slot<'a> = (usize, &'a str);

/// What the checks compare again and again, folded once for every entry.
struct Key {
    path: String,
    /// The number of its folder.
    folder: usize,
    old: String,
    new: String,
}

/// The keys of the entries, and the folders they are in.
fn keys_of(entries: &[PlanEntry]) -> (Vec<Key>, Vec<PathBuf>) {
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut numbers: HashMap<String, usize> = HashMap::new();
    let mut keys: Vec<Key> = Vec::with_capacity(entries.len());
    let mut last: Option<(&Path, usize)> = None;
    for entry in entries {
        let parent = entry.item.parent();
        let folder = match last {
            // Items of one folder usually follow each other.
            Some((same, folder)) if same.as_os_str() == parent.as_os_str() => folder,
            _ => *numbers.entry(fold_path(parent)).or_insert_with(|| {
                folders.push(parent.to_path_buf());
                folders.len() - 1
            }),
        };
        last = Some((parent, folder));
        keys.push(Key {
            path: fold_path(&entry.item.path),
            folder,
            old: fold_name(&entry.item.name),
            new: fold_name(&entry.new_name),
        });
    }
    (keys, folders)
}

/// Stored names in one folder, keyed by folded name.
type Listing = HashMap<String, Vec<String>>;

fn list(folder: &Path) -> std::io::Result<Listing> {
    let mut listing = Listing::new();
    for entry in std::fs::read_dir(verbatim_path(folder)?)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        listing.entry(fold_name(&name)).or_default().push(name);
    }
    Ok(listing)
}

const MAX_PATH_UNITS: usize = 32_000;
const LEGACY_PATH_UNITS: usize = 259;

pub fn check(proposals: Vec<Proposal>, protection: &Protection, mode: Check) -> Plan {
    let mut entries: Vec<PlanEntry> = proposals.into_iter().map(start_entry).collect();
    let (keys, folders) = keys_of(&entries);

    mark_duplicate_items(&mut entries, &keys);
    check_locations(&mut entries, &keys, protection);
    let listings = check_sources(&mut entries, &keys, &folders);
    mark_duplicate_targets(&mut entries, &keys);
    mark_existing_targets(&mut entries, &keys, &listings);
    check_path_lengths(&mut entries, &keys, &folders);
    if mode == Check::Full {
        check_access(&mut entries);
    }
    Plan {
        entries,
        check: mode,
    }
}

fn start_entry(proposal: Proposal) -> PlanEntry {
    let Proposal { item, new_name } = proposal;
    let (new_name, failure) = match new_name {
        Ok(name) => (name, None),
        Err(ApplyError::MissingValue(token)) => {
            (item.name.clone(), Some(Issue::MissingValue(token)))
        }
        Err(ApplyError::TooLong) => (item.name.clone(), Some(Issue::NameTooLong)),
    };
    let mut entry = PlanEntry {
        item,
        new_name,
        issues: failure.into_iter().collect(),
        fingerprint: None,
    };
    if entry.changed() {
        for issue in validate_name(&entry.new_name) {
            entry.add(issue);
        }
        add_warnings(&mut entry);
    }
    entry
}

fn add_warnings(entry: &mut PlanEntry) {
    let (old, new) = (&entry.item.name, &entry.new_name);
    let gained = |mark| new.starts_with(mark) && !old.starts_with(mark);
    let leading = gained(' ') || gained('.');
    let extension = |name: &str| split_name(name, entry.item.is_dir).1.map(fold_name);
    let extension_changed = extension(old) != extension(new);
    let case_only = fold_name(old) == fold_name(new);
    if leading {
        entry.add(Issue::LeadingSpaceOrDot);
    }
    if extension_changed {
        entry.add(Issue::ExtensionChanged);
    }
    if case_only {
        entry.add(Issue::CaseOnly);
    }
    if entry.item.is_read_only() && !entry.item.is_dir {
        entry.add(Issue::ReadOnly);
    }
    if entry.item.is_link {
        entry.add(Issue::Link);
    }
    if entry.item.is_hidden() {
        entry.add(Issue::Hidden);
    }
}

fn mark_duplicate_items(entries: &mut [PlanEntry], keys: &[Key]) {
    let mut seen = HashSet::new();
    for (entry, key) in entries.iter_mut().zip(keys) {
        if !seen.insert(key.path.as_str()) {
            entry.add(Issue::DuplicateItem);
        }
    }
}

fn check_locations(entries: &mut [PlanEntry], keys: &[Key], protection: &Protection) {
    for (entry, key) in entries.iter_mut().zip(keys).filter(|(e, _)| e.changed()) {
        if !entry.item.unicode_ok {
            entry.add(Issue::UnsupportedPath);
        }
        if protection.forbids_folded(&key.path) {
            entry.add(Issue::ProtectedLocation);
        }
    }
}

/// Lists every affected folder once and confirms that each source is there.
/// Returns the listings by folder number.
fn check_sources(
    entries: &mut [PlanEntry],
    keys: &[Key],
    folders: &[PathBuf],
) -> HashMap<usize, Listing> {
    let mut listings: HashMap<usize, Option<Listing>> = HashMap::new();
    for (entry, key) in entries.iter_mut().zip(keys) {
        if !entry.changed() {
            continue;
        }
        let listing = listings
            .entry(key.folder)
            .or_insert_with(|| list(&folders[key.folder]).ok());
        match listing {
            None => entry.add(Issue::AccessDenied),
            Some(listing) => {
                let present = listing
                    .get(&key.old)
                    .is_some_and(|names| names.contains(&entry.item.name));
                if !present {
                    entry.add(Issue::SourceMissing);
                }
            }
        }
    }
    listings
        .into_iter()
        .filter_map(|(folder, listing)| Some((folder, listing?)))
        .collect()
}

fn mark_duplicate_targets(entries: &mut [PlanEntry], keys: &[Key]) {
    let mut count: HashMap<Slot<'_>, usize> = HashMap::new();
    for (entry, key) in entries.iter().zip(keys) {
        if !entry.issues.contains(&Issue::DuplicateItem) {
            *count.entry((key.folder, &key.new)).or_default() += 1;
        }
    }
    for (entry, key) in entries.iter_mut().zip(keys) {
        if entry.changed() && count.get(&(key.folder, key.new.as_str())) > Some(&1) {
            entry.add(Issue::DuplicateTarget);
        }
    }
}

/// A target may be taken only by an item that this plan moves out of the way.
/// An item with an error does not move, so repeat until nothing changes.
fn mark_existing_targets(
    entries: &mut [PlanEntry],
    keys: &[Key],
    listings: &HashMap<usize, Listing>,
) {
    loop {
        let movers: HashMap<Slot<'_>, usize> = entries
            .iter()
            .zip(keys)
            .enumerate()
            .filter(|(_, (entry, _))| entry.changed() && !entry.has_error())
            .map(|(i, (_, key))| ((key.folder, key.old.as_str()), i))
            .collect();
        let mut newly_blocked = false;
        for (i, (entry, key)) in entries.iter_mut().zip(keys).enumerate() {
            if !entry.changed() || entry.issues.contains(&Issue::TargetExists) {
                continue;
            }
            let Some(present) = listings.get(&key.folder).and_then(|l| l.get(&key.new)) else {
                continue;
            };
            if key.new == key.old {
                // Only the case changes, unless a case-sensitive folder holds both.
                if present.contains(&entry.new_name) {
                    entry.add(Issue::TargetExists);
                    newly_blocked = true;
                }
                continue;
            }
            match movers.get(&(key.folder, key.new.as_str())) {
                Some(&other) if other != i => entry.add(Issue::UsesTemporaryName),
                _ => {
                    entry.add(Issue::TargetExists);
                    newly_blocked = true;
                }
            }
        }
        if !newly_blocked {
            break;
        }
    }
}

/// Lengths after any containing folders have been renamed too.
fn check_path_lengths(entries: &mut [PlanEntry], keys: &[Key], folders: &[PathBuf]) {
    let renamed_folders: HashMap<&str, String> = entries
        .iter()
        .zip(keys)
        .filter(|(e, _)| e.item.is_dir && e.changed())
        .map(|(e, key)| (key.path.as_str(), e.new_name.clone()))
        .collect();
    let results: Vec<PathBuf> = folders
        .iter()
        .map(|folder| {
            let mut original = PathBuf::new();
            let mut result = PathBuf::new();
            for component in folder.components() {
                original.push(component);
                match renamed_folders.get(fold_path(&original).as_str()) {
                    Some(new_name) => result.push(new_name),
                    None => result.push(component),
                }
            }
            result
        })
        .collect();
    for (entry, key) in entries.iter_mut().zip(keys).filter(|(e, _)| e.changed()) {
        let result = results[key.folder].join(&entry.new_name);
        let units = result.to_string_lossy().encode_utf16().count();
        if units > MAX_PATH_UNITS {
            entry.add(Issue::PathTooLong);
        } else if units > LEGACY_PATH_UNITS {
            entry.add(Issue::LongPath);
        }
    }
}

fn check_access(entries: &mut [PlanEntry]) {
    for entry in entries.iter_mut().filter(|e| e.changed()) {
        if entry.has_error() {
            continue;
        }
        match rename_access(&entry.item.path) {
            Access::Ok => {}
            Access::InUse => entry.add(Issue::InUse),
            Access::Missing => entry.add(Issue::SourceMissing),
            Access::Denied | Access::Other(_) => entry.add(Issue::AccessDenied),
        }
        if entry.has_error() {
            continue;
        }
        match probe(&entry.item.path) {
            Ok(Some(found)) if found.name == entry.item.name => {
                entry.fingerprint = Some(found.fingerprint);
            }
            Ok(_) => entry.add(Issue::SourceMissing),
            Err(_) => entry.add(Issue::AccessDenied),
        }
    }
}
