//! The order in which items are numbered, and what happens to numbers that are
//! in use already.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::meta::Metadata;
use crate::pipeline::Batch;
use crate::template::{Counter, read_counter};

/// What decides who comes first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberOrder {
    /// As listed, which the user may have arranged by hand.
    #[default]
    List,
    /// By name, with 2 before 10.
    Name,
    Created,
    Modified,
    /// By the date a photo was taken or, without one, that of its last change.
    Taken,
}

/// What to do about names in the folder that carry a number of the same kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Existing {
    /// Start at the first number regardless.
    #[default]
    Ignore,
    /// Go on after the highest one.
    Continue,
    /// Use the free numbers first, then go on.
    FillGaps,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    pub order: NumberOrder,
    pub descending: bool,
    pub existing: Existing,
}

impl Numbering {
    /// Whether it is what every version of the program does.
    pub fn is_plain(&self) -> bool {
        *self == Numbering::default()
    }
}

/// Where an item stands among all items and among those of its folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub all: usize,
    pub folder: usize,
}

/// Names that may carry a number of the series a rule writes.
pub(crate) struct Series {
    pub pattern: Regex,
    pub counter: Counter,
}

impl Series {
    /// The number a name carries, without its extension.
    fn number(&self, stem: &str) -> Option<i64> {
        let found = self.pattern.captures(stem)?;
        read_counter(found.get(1)?.as_str(), &self.counter)
    }

    /// Which turn a number is, rounded down, and whether it is exactly that.
    fn turn(&self, value: i64) -> Option<(i64, bool)> {
        let distance = value.checked_sub(self.counter.start)?;
        let step = self.counter.step;
        if step == 0 {
            return None;
        }
        let turn = distance.checked_div_euclid(step)?;
        // div_euclid rounds up when dividing by a negative step.
        let exact = distance.rem_euclid(step) == 0;
        Some((if !exact && step < 0 { turn - 1 } else { turn }, exact))
    }
}

fn date_order(a: &Metadata, b: &Metadata, order: NumberOrder) -> Ordering {
    let date = |m: &Metadata| match order {
        NumberOrder::Created => m.created,
        NumberOrder::Taken => m.exif.as_ref().and_then(|e| e.taken).or(m.modified),
        _ => m.modified,
    };
    // Items without a date come last.
    match (date(a), date(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

/// Everyone's place. Equals keep the order of the list, so that the result is
/// the same every time.
pub(crate) fn places(batch: &Batch<'_>, numbering: Numbering) -> Vec<Place> {
    let items = batch.items;
    let mut order: Vec<usize> = (0..items.len()).collect();
    let compare = |a: &usize, b: &usize| {
        let (a, b) = (&items[*a], &items[*b]);
        match numbering.order {
            NumberOrder::List => Ordering::Equal,
            NumberOrder::Name => (batch.compare)(a.name, b.name),
            by => date_order(a.meta, b.meta, by),
        }
    };
    if numbering.order != NumberOrder::List {
        order.sort_by(compare);
    }
    if numbering.descending {
        order.reverse();
    }
    let mut places = vec![Place::default(); items.len()];
    let mut in_folder: HashMap<usize, usize> = HashMap::new();
    for (all, &item) in order.iter().enumerate() {
        let next = in_folder.entry(items[item].folder).or_default();
        places[item] = Place { all, folder: *next };
        *next += 1;
    }
    places
}

/// Moves the places on to numbers not in use. `keeps(item, turn)` tells whether
/// the item, given that turn, would end up with the name it has now; such items
/// are left as they are.
pub(crate) fn settle(
    batch: &Batch<'_>,
    existing: Existing,
    series: &Series,
    places: &mut [Place],
    keeps: &dyn Fn(usize, usize) -> bool,
) {
    let per_folder = series.counter.per_folder;
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, item) in batch.items.iter().enumerate() {
        let group = if per_folder { item.folder } else { 0 };
        groups.entry(group).or_default().push(i);
    }
    for mut members in groups.into_values() {
        let mut used: HashSet<usize> = HashSet::new();
        let mut next = 0usize;
        let mut occupy = |value: i64| {
            let Some((turn, exact)) = series.turn(value) else {
                return;
            };
            if let Ok(turn) = usize::try_from(turn) {
                next = next.max(turn.saturating_add(1));
                if exact {
                    used.insert(turn);
                }
            }
        };
        let folders: HashSet<usize> = members.iter().map(|&i| batch.items[i].folder).collect();
        for folder in folders {
            for name in batch.others.get(folder).into_iter().flatten() {
                let number = |stem: &str| series.number(stem);
                // Whether a neighbour is a folder does not matter here.
                let (stem, _) = crate::pipeline::split_name(name, false);
                if let Some(value) = number(stem).or_else(|| number(name)) {
                    occupy(value);
                }
            }
        }
        members.retain(|&i| {
            let item = &batch.items[i];
            let (stem, _) = crate::pipeline::split_name(item.name, item.is_dir);
            let Some(value) = series.number(stem) else {
                return true;
            };
            let turn = match series.turn(value) {
                Some((turn, true)) => usize::try_from(turn).ok(),
                _ => None,
            };
            let Some(turn) = turn.filter(|&turn| keeps(i, turn)) else {
                return true;
            };
            occupy(value);
            places[i] = Place {
                all: turn,
                folder: turn,
            };
            false
        });
        members.sort_by_key(|&i| {
            if per_folder {
                places[i].folder
            } else {
                places[i].all
            }
        });
        let mut turn = if existing == Existing::Continue {
            next
        } else {
            0
        };
        for i in members {
            while existing == Existing::FillGaps && used.contains(&turn) {
                turn += 1;
            }
            places[i] = Place {
                all: turn,
                folder: turn,
            };
            turn += 1;
        }
    }
}
#[cfg(test)]
mod tests {
    use jiff::civil::DateTime;

    use super::*;
    use crate::{Action, NameInput, Pipeline, Position, Rule, Target};

    /// Shorter names first, then by letter: enough of a natural order here.
    fn natural(a: &str, b: &str) -> Ordering {
        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
    }

    /// Names with the folder they are in and the day they were changed.
    fn run(rules: &[Rule], items: &[(&str, usize, i8)], others: &[&[&str]]) -> Vec<String> {
        let metas: Vec<Metadata> = items
            .iter()
            .map(|(_, _, day)| Metadata {
                modified: DateTime::new(2026, 1, *day, 0, 0, 0, 0).ok(),
                ..Metadata::default()
            })
            .collect();
        let inputs: Vec<NameInput<'_>> = items
            .iter()
            .zip(&metas)
            .map(|((name, folder, _), meta)| NameInput {
                name,
                is_dir: false,
                parents: &[],
                folder: *folder,
                meta,
            })
            .collect();
        let others: Vec<Vec<String>> = others
            .iter()
            .map(|names| names.iter().map(|n| n.to_string()).collect())
            .collect();
        Pipeline::compile(rules)
            .unwrap()
            .apply_all(&Batch {
                items: &inputs,
                others: &others,
                compare: &natural,
            })
            .into_iter()
            .map(Result::unwrap)
            .collect()
    }

    fn template(source: &str, order: NumberOrder, existing: Existing) -> Vec<Rule> {
        vec![Rule::new(Action::Template {
            template: source.into(),
            numbering: Numbering {
                order,
                descending: false,
                existing,
            },
        })]
    }

    #[test]
    fn the_order_decides_the_number_not_the_place_in_the_list() {
        let items = [("p10.x", 0, 1), ("p2.x", 1, 3), ("p1.x", 0, 2)];
        let by = |order, source: &str| run(&template(source, order, Existing::Ignore), &items, &[]);
        assert_eq!(by(NumberOrder::List, "{n}"), ["1.x", "2.x", "3.x"]);
        assert_eq!(by(NumberOrder::Name, "{n}"), ["3.x", "2.x", "1.x"]);
        assert_eq!(by(NumberOrder::Modified, "{n}"), ["1.x", "3.x", "2.x"]);
        // Without a photo date the date of the last change decides.
        assert_eq!(by(NumberOrder::Taken, "{a}"), ["a.x", "c.x", "b.x"]);
        // Within a folder the same order applies.
        assert_eq!(by(NumberOrder::Name, "{nf}"), ["2.x", "1.x", "1.x"]);
        let descending = Rule::new(Action::Template {
            template: "{n}".into(),
            numbering: Numbering {
                order: NumberOrder::Name,
                descending: true,
                existing: Existing::Ignore,
            },
        });
        assert_eq!(run(&[descending], &items, &[]), ["1.x", "2.x", "3.x"]);
    }

    #[test]
    fn continues_after_or_fills_between_numbers_in_use() {
        let items = [("a.jpg", 0, 1), ("b.jpg", 0, 1), ("c.png", 0, 1)];
        // Another trip, a number of other digits and a folder do not count.
        let others: &[&[&str]] = &[&[
            "台南_001.jpg",
            "台南_003.PNG",
            "台南_7.jpg",
            "高雄_050.jpg",
            "台南_002x.jpg",
        ]];
        let with = |existing| {
            let rules = template("台南_{n:3}", NumberOrder::List, existing);
            run(&rules, &items, others)
        };
        assert_eq!(
            with(Existing::Continue),
            ["台南_004.jpg", "台南_005.jpg", "台南_006.png"]
        );
        assert_eq!(
            with(Existing::FillGaps),
            ["台南_002.jpg", "台南_004.jpg", "台南_005.png"]
        );
        assert_eq!(with(Existing::Ignore)[0], "台南_001.jpg");
    }

    #[test]
    fn items_that_are_right_already_keep_their_number() {
        let items = [
            ("新照片.jpg", 0, 1),
            ("台南_002.jpg", 0, 1),
            ("IMG_9.jpg", 0, 1),
            ("台南_001.jpg", 0, 1),
        ];
        for existing in [Existing::Continue, Existing::FillGaps] {
            assert_eq!(
                run(
                    &template("台南_{n:3}", NumberOrder::List, existing),
                    &items,
                    &[&[]]
                ),
                [
                    "台南_003.jpg",
                    "台南_002.jpg",
                    "台南_004.jpg",
                    "台南_001.jpg"
                ]
            );
        }
        // The current name is part of the new one here, so nothing is right yet.
        assert_eq!(
            run(
                &template("{name}_{n:3}", NumberOrder::List, Existing::Continue),
                &items[1..2],
                &[&["東_004.x"]]
            ),
            ["台南_002_005.jpg"]
        );
    }

    #[test]
    fn dates_steps_folders_and_letters_continue_too() {
        // The day may differ within one series.
        let rules = template("{date}_{n:2}", NumberOrder::List, Existing::Continue);
        assert_eq!(
            run(&rules, &[("a.x", 0, 5)], &[&["20251231_08.x", "123_99.x"]]),
            ["20260105_09.x"]
        );
        // 10, 15, 20, …: 17 is between two turns.
        let rules = template("s{n:1,10,5}", NumberOrder::List, Existing::Continue);
        assert_eq!(run(&rules, &[("a.x", 0, 5)], &[&["s17.x"]]), ["s20.x"]);
        // Downwards from 9.
        let rules = template("s{n:1,9,-2}", NumberOrder::List, Existing::Continue);
        assert_eq!(run(&rules, &[("a.x", 0, 5)], &[&["s6.x"]]), ["s5.x"]);
        // Each folder goes on from its own numbers.
        let rules = template("s{nf}", NumberOrder::List, Existing::Continue);
        let items = [("a.x", 0, 1), ("b.x", 1, 1), ("c.x", 0, 1)];
        assert_eq!(
            run(&rules, &items, &[&["s4.x"], &["s1.x"]]),
            ["s5.x", "s2.x", "s6.x"]
        );
        let rules = template("附件{A}", NumberOrder::List, Existing::FillGaps);
        assert_eq!(
            run(&rules, &items, &[&["附件B.pdf"], &[]]),
            ["附件A.x", "附件C.x", "附件D.x"]
        );
    }

    #[test]
    fn the_numbering_rule_reads_numbers_at_its_end_of_the_name() {
        let rule = |position, existing| {
            [Rule::on(
                Target::Stem,
                Action::Number {
                    start: 1,
                    step: 1,
                    padding: 3,
                    separator: "_".into(),
                    position,
                    per_folder: false,
                    numbering: Numbering {
                        existing,
                        ..Numbering::default()
                    },
                },
            )]
        };
        let items = [("海邊.jpg", 0, 1)];
        let others: &[&[&str]] = &[&["夜市_004.jpg", "009_早餐.jpg"]];
        assert_eq!(
            run(&rule(Position::End, Existing::Continue), &items, others),
            ["海邊_005.jpg"]
        );
        assert_eq!(
            run(&rule(Position::Start, Existing::Continue), &items, others),
            ["010_海邊.jpg"]
        );
        // In the middle there is nothing to go by.
        assert_eq!(
            run(
                &rule(Position::FromStart(1), Existing::Continue),
                &items,
                others
            ),
            ["海001邊.jpg"]
        );
    }

    #[test]
    fn older_files_mean_what_they_meant() {
        let old = r#"{"type":"template","template":"{n}"}"#;
        let action: Action = serde_json::from_str(old).unwrap();
        assert_eq!(action, Action::template("{n}"));
        // And a plain rule is written as older versions wrote it.
        assert_eq!(serde_json::to_string(&action).unwrap(), old);
    }
}
