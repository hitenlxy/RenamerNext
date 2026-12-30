//! Connects the rule engine to the list of items, without any user interface.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rn_config::CsvMapping;
use rn_core::{
    Batch, CompileError, Example, MetaNeeds, Metadata, NameInput, Pipeline, Rule, infer,
};
use rn_fs::{
    FileItem, fold_name, fold_path, item_from_path, list_directory, natural_cmp, read_metadata,
};
use rn_journal::JournalItem;
use rn_safety::{Check, Plan, Proposal, Protection, check};

#[derive(Debug, Clone)]
pub struct Row {
    pub item: FileItem,
    /// Ticked by the user.
    pub selected: bool,
    /// Passes the name filter; rows that do not are neither shown nor renamed.
    pub matches: bool,
}

impl Row {
    pub fn new(item: FileItem) -> Row {
        Row {
            item,
            selected: true,
            matches: true,
        }
    }

    /// Whether the rules apply to this row.
    pub fn included(&self) -> bool {
        self.selected && self.matches
    }
}

/// Where new names come from.
#[derive(Clone)]
pub enum Source {
    Rules(Vec<Rule>),
    Csv(Arc<CsvMapping>),
}

/// New names typed by hand, by the `fold_path` of their item. They take
/// precedence over whatever the rules or the table say.
pub type Manual = HashMap<String, String>;

pub struct Preview {
    pub plan: Plan,
    /// For each row, its index in `plan.entries`; `None` if not included.
    pub entry_of_row: Vec<Option<usize>>,
    /// CSV rows that matched no selected item.
    pub csv_unused: usize,
}

/// Tags already read, so that typing in a rule does not reread every file.
#[derive(Default)]
pub struct MetaCache {
    entries: HashMap<PathBuf, Cached>,
}

struct Cached {
    size: u64,
    modified: Option<SystemTime>,
    needs: MetaNeeds,
    meta: Metadata,
}

impl MetaCache {
    fn get(&mut self, item: &FileItem, needs: MetaNeeds) -> Metadata {
        let fresh = self.entries.get(&item.path).is_some_and(|c| {
            c.size == item.size
                && c.modified == item.modified
                && (c.needs.exif || !needs.exif)
                && (c.needs.id3 || !needs.id3)
                && (c.needs.image || !needs.image)
        });
        if !fresh {
            let meta = read_metadata(item, needs);
            self.entries.insert(
                item.path.clone(),
                Cached {
                    size: item.size,
                    modified: item.modified,
                    needs,
                    meta,
                },
            );
        }
        self.entries[&item.path].meta.clone()
    }
}

/// A folder that holds some of the items.
struct Folder {
    path: PathBuf,
    parents: Vec<String>,
}

/// The folders of the items, and which of them each item is in.
fn folders_of(items: &[&FileItem]) -> (Vec<Folder>, Vec<usize>) {
    let mut folders: Vec<Folder> = Vec::new();
    let mut numbers: HashMap<&Path, usize> = HashMap::new();
    let mut folder_of = Vec::with_capacity(items.len());
    for item in items {
        let number = *numbers.entry(item.parent()).or_insert_with(|| {
            folders.push(Folder {
                path: item.parent().to_path_buf(),
                parents: item.parent_names(),
            });
            folders.len() - 1
        });
        folder_of.push(number);
    }
    (folders, folder_of)
}

/// The new names of the included items according to the rules.
fn apply_rules(
    items: &[&FileItem],
    rules: &[Rule],
    cache: &mut MetaCache,
) -> Result<Vec<Result<String, rn_core::ApplyError>>, CompileError> {
    let pipeline = Pipeline::compile(rules)?;
    let (folders, folder_of) = folders_of(items);
    let mut others: Vec<Vec<String>> = Vec::new();
    if pipeline.needs_neighbours() {
        let mut own: Vec<HashSet<String>> = vec![HashSet::new(); folders.len()];
        for (item, &folder) in items.iter().zip(&folder_of) {
            own[folder].insert(fold_name(&item.name));
        }
        for (folder, own) in folders.iter().zip(own) {
            // A folder that cannot be read has no numbers to go by. Should one
            // be taken after all, the plan reports the conflict.
            let names = list_directory(&folder.path).unwrap_or_default();
            others.push(
                names
                    .into_iter()
                    .map(|item| item.name)
                    .filter(|name| !own.contains(&fold_name(name)))
                    .collect(),
            );
        }
    }
    let metas: Vec<Metadata> = items
        .iter()
        .map(|item| cache.get(item, pipeline.needs()))
        .collect();
    let inputs: Vec<NameInput<'_>> = items
        .iter()
        .zip(&folder_of)
        .zip(&metas)
        .map(|((item, &folder), meta)| NameInput {
            name: &item.name,
            is_dir: item.is_dir,
            parents: &folders[folder].parents,
            folder,
            meta,
        })
        .collect();
    Ok(pipeline.apply_all(&Batch {
        items: &inputs,
        others: &others,
        compare: &natural_cmp,
    }))
}

/// Works on included items only: the others neither change nor count.
pub fn build_preview(
    rows: &[Row],
    source: &Source,
    manual: &Manual,
    cache: &mut MetaCache,
    protection: &Protection,
    mode: Check,
) -> Result<Preview, CompileError> {
    let mut entry_of_row = Vec::with_capacity(rows.len());
    let mut items = Vec::new();
    for row in rows {
        entry_of_row.push(row.included().then_some(items.len()));
        if row.included() {
            items.push(&row.item);
        }
    }
    let mut csv_unused = 0;
    let mut new_names = match source {
        Source::Rules(rules) => apply_rules(&items, rules, cache)?,
        Source::Csv(mapping) => {
            let mut used = HashSet::new();
            let names = items
                .iter()
                .map(|item| {
                    Ok(match mapping.lookup(item.parent(), &item.name) {
                        Some((row, new_name)) => {
                            used.insert(row);
                            new_name.to_string()
                        }
                        None => item.name.clone(),
                    })
                })
                .collect();
            csv_unused = mapping.len().saturating_sub(used.len());
            names
        }
    };
    if !manual.is_empty() {
        for (item, name) in items.iter().zip(&mut new_names) {
            if let Some(typed) = manual.get(&fold_path(&item.path)) {
                *name = Ok(typed.clone());
            }
        }
    }
    let proposals = items
        .into_iter()
        .zip(new_names)
        .map(|(item, new_name)| Proposal {
            item: item.clone(),
            new_name,
        })
        .collect();
    Ok(Preview {
        plan: check(proposals, protection, mode),
        entry_of_row,
        csv_unused,
    })
}

/// Rules that would give the names typed by hand, and what else they do.
pub struct Guess {
    pub rules: Vec<Rule>,
    /// How many of the items compared would change.
    pub changes: usize,
    /// How many would end up without a name of their own.
    pub clashes: usize,
    /// Old and new names of items other than those typed by hand.
    pub others: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Guesses {
    /// The likeliest first.
    pub found: Vec<Guess>,
    /// How many names were typed by hand.
    pub examples: usize,
    /// How many items the guesses were tried on, and how many there are.
    pub compared: usize,
    pub listed: usize,
}

/// Finds rules behind the names typed by hand and tries them on the other
/// items. Rules that come to the same are listed once.
pub fn guess_rules(rows: &[Row], manual: &Manual, go_on: &dyn Fn() -> bool) -> Guesses {
    const COMPARED: usize = 3000;
    const SHOWN: usize = 6;
    const OTHERS: usize = 4;
    const EVERYTHING: MetaNeeds = MetaNeeds {
        exif: true,
        id3: true,
        image: true,
    };
    let mut items: Vec<&FileItem> = rows
        .iter()
        .filter(|r| r.included())
        .map(|r| &r.item)
        .collect();
    let typed: Vec<(usize, &str)> = items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| Some((at, manual.get(&fold_path(&item.path))?.as_str())))
        .collect();
    let listed = items.len();
    items.truncate(COMPARED.max(typed.last().map_or(0, |(at, _)| at + 1)));
    let mut result = Guesses {
        examples: typed.len(),
        compared: items.len(),
        listed,
        ..Guesses::default()
    };
    let mut cache = MetaCache::default();
    let (folders, folder_of) = folders_of(&items);
    let metas: Vec<Metadata> = typed
        .iter()
        .map(|&(at, _)| cache.get(items[at], EVERYTHING))
        .collect();
    let examples: Vec<Example<'_>> = typed
        .iter()
        .zip(&metas)
        .map(|(&(at, new), meta)| Example {
            input: NameInput {
                name: &items[at].name,
                is_dir: items[at].is_dir,
                parents: &folders[folder_of[at]].parents,
                folder: folder_of[at],
                meta,
            },
            index: at,
            folder_index: folder_of[..at]
                .iter()
                .filter(|f| **f == folder_of[at])
                .count(),
            new,
        })
        .collect();

    let mut seen: Vec<Vec<Option<String>>> = Vec::new();
    for rules in infer(&examples) {
        if !go_on() {
            return Guesses::default();
        }
        let Ok(names) = apply_rules(&items, &rules, &mut cache) else {
            continue;
        };
        let names: Vec<Option<String>> = names.into_iter().map(Result::ok).collect();
        let right = typed
            .iter()
            .all(|&(at, new)| names[at].as_deref() == Some(new));
        if !right || seen.contains(&names) {
            continue;
        }
        let mut taken: HashMap<(usize, String), usize> = HashMap::new();
        for (name, folder) in names.iter().zip(&folder_of) {
            if let Some(name) = name {
                *taken.entry((*folder, fold_name(name))).or_default() += 1;
            }
        }
        let alone = names.iter().zip(&folder_of).filter(|(name, folder)| {
            name.as_ref()
                .is_some_and(|name| taken[&(**folder, fold_name(name))] == 1)
        });
        let clashes = names.len() - alone.count();
        let pairs = |changed: bool| {
            let (items, names, typed) = (&items, &names, &typed);
            (0..names.len()).filter_map(move |at| {
                let new = names[at].as_ref()?;
                let hand = typed.iter().any(|(t, _)| *t == at);
                (!hand && (*new != items[at].name) == changed)
                    .then(|| (items[at].name.clone(), new.clone()))
            })
        };
        let others: Vec<_> = pairs(true).chain(pairs(false)).take(OTHERS).collect();
        let changes = names
            .iter()
            .zip(&items)
            .filter(|(new, item)| new.as_ref().is_some_and(|new| *new != item.name))
            .count();
        result.found.push(Guess {
            rules,
            changes,
            clashes,
            others,
        });
        seen.push(names);
    }
    let examples = result.examples;
    // What gives two items one name, or does nothing for the others, is
    // hardly what was meant.
    result
        .found
        .sort_by_key(|g| (g.clashes > 0, g.changes <= examples));
    result.found.truncate(SHOWN);
    result
}

/// Translates paths after a batch, including paths below renamed folders.
#[derive(Default)]
pub struct Remap(HashMap<String, String>);

impl Remap {
    /// From the names before a batch to the names after it.
    pub fn after_rename(items: &[JournalItem]) -> Remap {
        Remap(
            items
                .iter()
                .map(|i| (fold_path(&Path::new(&i.folder).join(&i.old)), i.new.clone()))
                .collect(),
        )
    }

    /// From the names after a batch back to the names before it.
    pub fn after_restore(items: &[JournalItem]) -> Remap {
        let forward = Remap::after_rename(items);
        Remap(
            items
                .iter()
                .map(|i| {
                    let renamed = forward.apply(&Path::new(&i.folder).join(&i.old));
                    (fold_path(&renamed), i.old.clone())
                })
                .collect(),
        )
    }

    pub fn apply(&self, path: &Path) -> PathBuf {
        let mut walked = PathBuf::new();
        let mut result = PathBuf::new();
        for component in path.components() {
            walked.push(component);
            match self.0.get(&fold_path(&walked)) {
                Some(name) => result.push(name),
                None => result.push(component),
            }
        }
        result
    }
}

/// Points the list at the items' current names and ticks the moved rows as
/// asked: off after renaming, so that the same rules are not applied twice by
/// accident, and on again after an undo.
pub fn refresh_rows(rows: &mut [Row], remap: &Remap, ticked: bool) {
    for row in rows {
        let new_path = remap.apply(&row.item.path);
        if new_path == row.item.path {
            continue;
        }
        if let Ok(item) = item_from_path(&new_path) {
            row.item = item;
            row.selected = ticked;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rn_core::{Action, Existing, NumberOrder, Numbering, Position};
    use rn_fs::testing::Sandbox;

    fn rows(sandbox: &Sandbox, names: &[&str]) -> Vec<Row> {
        names
            .iter()
            .map(|n| Row::new(item_from_path(&sandbox.path(n)).unwrap()))
            .collect()
    }

    fn preview(rows: &[Row], source: Source) -> Preview {
        build_preview(
            rows,
            &source,
            &Manual::new(),
            &mut MetaCache::default(),
            &Protection::default(),
            Check::Preview,
        )
        .unwrap()
    }

    fn new_names(preview: &Preview) -> Vec<&str> {
        preview
            .plan
            .entries
            .iter()
            .map(|e| e.new_name.as_str())
            .collect()
    }

    #[test]
    fn numbering_skips_unselected_rows_and_restarts_per_folder() {
        let sandbox = Sandbox::new("engine");
        for name in ["a/1", "a/2", "a/3", "b/4"] {
            sandbox.file(name, "");
        }
        let mut rows = rows(&sandbox, &["a/1", "a/2", "a/3", "b/4"]);
        rows[1].selected = false;
        let number = |per_folder| {
            Source::Rules(vec![Rule::new(Action::Number {
                start: 1,
                step: 1,
                padding: 2,
                separator: "-".into(),
                position: Position::End,
                per_folder,
                numbering: Numbering::default(),
            })])
        };
        let all = preview(&rows, number(false));
        assert_eq!(new_names(&all), ["1-01", "3-02", "4-03"]);
        assert_eq!(all.entry_of_row, [Some(0), None, Some(1), Some(2)]);
        assert_eq!(
            new_names(&preview(&rows, number(true))),
            ["1-01", "3-02", "4-01"]
        );
        // A row hidden by the name filter counts no more than an unticked one.
        rows[0].matches = false;
        assert_eq!(new_names(&preview(&rows, number(false))), ["3-01", "4-02"]);
    }

    #[test]
    fn numbers_on_disk_and_folder_names_reach_the_rules() {
        let sandbox = Sandbox::new("enginenumbers");
        for name in [
            "旅行/台南/台南_001.jpg",
            "旅行/台南/台南_003.jpg",
            "旅行/台南/b10.jpg",
            "旅行/台南/b9.jpg",
        ] {
            sandbox.file(name, "");
        }
        let mut rows = rows(
            &sandbox,
            &[
                "旅行/台南/b10.jpg",
                "旅行/台南/b9.jpg",
                "旅行/台南/台南_003.jpg",
            ],
        );
        let rules = |template: &str, existing| {
            Source::Rules(vec![Rule::new(Action::Template {
                template: template.into(),
                numbering: Numbering {
                    order: NumberOrder::Name,
                    descending: false,
                    existing,
                },
            })])
        };
        // One file is not listed at all, another one is but keeps its number.
        assert_eq!(
            new_names(&preview(&rows, rules("{parent}_{n:3}", Existing::Continue))),
            ["台南_005.jpg", "台南_004.jpg", "台南_003.jpg"]
        );
        rows[2].selected = false;
        assert_eq!(
            new_names(&preview(&rows, rules("{parent}_{n:3}", Existing::FillGaps))),
            ["台南_004.jpg", "台南_002.jpg"]
        );
        assert_eq!(
            new_names(&preview(&rows, rules("{parent:2}{a}", Existing::Ignore))),
            ["旅行b.jpg", "旅行a.jpg"]
        );
    }

    #[test]
    fn typed_names_win_and_give_away_the_rule_behind_them() {
        let sandbox = Sandbox::new("enginemanual");
        for name in ["甲/IMG_3821.jpg", "甲/IMG_3822.jpg", "乙/IMG_3823.jpg"] {
            sandbox.file(name, "");
        }
        let mut rows = rows(
            &sandbox,
            &["甲/IMG_3821.jpg", "甲/IMG_3822.jpg", "乙/IMG_3823.jpg"],
        );
        let key = |name: &str| fold_path(&sandbox.path(name));
        let mut manual = Manual::from([(key("甲/IMG_3822.jpg"), "手動.jpg".to_string())]);
        // Even where the rule has nothing to offer.
        let source = Source::Rules(vec![Rule::new(Action::template("{id3.title}"))]);
        let preview = build_preview(
            &rows,
            &source,
            &manual,
            &mut MetaCache::default(),
            &Protection::default(),
            Check::Preview,
        )
        .unwrap();
        assert_eq!(new_names(&preview)[1], "手動.jpg");
        assert_eq!(preview.plan.errors(), 2);

        manual = Manual::from([(key("甲/IMG_3821.jpg"), "台南旅遊_001.jpg".to_string())]);
        let guesses = guess_rules(&rows, &manual, &|| true);
        assert_eq!((guesses.examples, guesses.compared), (1, 3));
        let first = &guesses.found[0];
        assert_eq!((first.changes, first.clashes), (3, 0));
        assert_eq!(first.others[0].1, "台南旅遊_002.jpg");
        assert!(
            guesses.found.len() > 1,
            "other readings are offered as well"
        );
        let names: Vec<_> = guesses.found.iter().map(|g| &g.others).collect();
        assert!((1..names.len()).all(|i| !names[..i].contains(&names[i])));

        // The second example settles what the first left open.
        manual.insert(key("乙/IMG_3823.jpg"), "台南旅遊_001.jpg".to_string());
        let guesses = guess_rules(&rows, &manual, &|| true);
        assert_eq!(guesses.found[0].others[0].1, "台南旅遊_002.jpg");
        rows[0].selected = false;
        assert_eq!(guess_rules(&rows, &manual, &|| true).examples, 1);
        assert!(guess_rules(&rows, &manual, &|| false).found.is_empty());
    }

    #[test]
    fn csv_names_and_unused_rows() {
        let sandbox = Sandbox::new("enginecsv");
        sandbox.file("x", "");
        sandbox.file("y", "");
        let mapping = CsvMapping::parse(b"x,z\nmissing,q\n").unwrap();
        let result = preview(&rows(&sandbox, &["x", "y"]), Source::Csv(Arc::new(mapping)));
        assert_eq!(new_names(&result), ["z", "y"]);
        assert_eq!(result.csv_unused, 1);
    }

    #[test]
    fn paths_follow_renamed_folders_both_ways() {
        let item = |folder: &str, old: &str, new: &str| JournalItem {
            folder: folder.into(),
            old: old.into(),
            new: new.into(),
            temporary: "t".into(),
            via_temporary: false,
            depth: 0,
            fingerprint: rn_fs::Fingerprint {
                volume: 0,
                id_high: 0,
                id_low: 0,
                stable: true,
                is_dir: true,
                size: 0,
                created: 0,
                modified: 0,
            },
        };
        let items = [
            item(r"C:\r\dir", "file", "FILE2"),
            item(r"C:\r", "dir", "folder"),
        ];
        let before = Path::new(r"C:\r\dir\file");
        let after = Remap::after_rename(&items).apply(before);
        assert_eq!(after, Path::new(r"C:\r\folder\FILE2"));
        assert_eq!(Remap::after_restore(&items).apply(&after), before);
    }
}
