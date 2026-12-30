//! Turns text selected in one name into a rule for all of them.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::pipeline::split_name;
use crate::rules::{Action, Occurrence, Position, Rule, Target};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Remove,
    ReplaceWith(String),
    /// Removes what stands before the selection.
    RemoveBefore,
    RemoveAfter,
    KeepOnly,
}

/// How a selection in one name applies to the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Generalize {
    /// Wherever the same text occurs.
    #[default]
    SameText,
    /// At the same place, counted in visible characters.
    SamePlace,
}

/// Widens a byte range to whole visible characters, so that neither an emoji
/// nor a letter with its accents can be cut in two.
pub fn snap_to_characters(text: &str, range: Range<usize>) -> Range<usize> {
    let (low, high) = (range.start.min(range.end), range.start.max(range.end));
    let mut start = text.len().min(low);
    let mut end = 0;
    for (at, character) in text.grapheme_indices(true) {
        let next = at + character.len();
        if at <= low && low < next {
            start = at;
        }
        if at < high {
            end = next;
        }
    }
    start..end.max(start)
}

pub fn picked_text(name: &str, range: Range<usize>) -> &str {
    &name[snap_to_characters(name, range)]
}

fn count(text: &str) -> usize {
    text.graphemes(true).count()
}

/// The rules that make `edit` to the text at `range` of `name`. `None` for an
/// empty selection.
pub fn rules_for(
    name: &str,
    is_dir: bool,
    range: Range<usize>,
    edit: &Edit,
    how: Generalize,
) -> Option<Vec<Rule>> {
    let range = snap_to_characters(name, range);
    if range.is_empty() {
        return None;
    }
    let (stem, extension) = split_name(name, is_dir);
    // The part the selection lies in, and where that part begins.
    let (target, part, offset) = match extension {
        _ if range.end <= stem.len() => (Target::Stem, stem, 0),
        Some(extension) if range.start > stem.len() => {
            (Target::Extension, extension, stem.len() + 1)
        }
        _ => (Target::Full, name, 0),
    };
    let (start, end) = (range.start - offset, range.end - offset);
    let text = part[start..end].to_string();
    let (before, length, after) = (count(&part[..start]), count(&text), count(&part[end..]));
    // A selection that reaches the end means "the last characters" elsewhere.
    let from_end = after == 0 && before > 0;
    let skip = if from_end { 0 } else { before };

    let actions = match (edit, how) {
        (Edit::Remove, Generalize::SameText) => vec![Action::RemoveText {
            text,
            case_sensitive: true,
        }],
        (Edit::ReplaceWith(replace), Generalize::SameText) => vec![Action::Replace {
            find: text,
            replace: replace.clone(),
            case_sensitive: true,
            occurrence: Occurrence::All,
        }],
        (Edit::RemoveBefore | Edit::RemoveAfter, Generalize::SameText) => vec![Action::Cut {
            marker: text,
            after: *edit == Edit::RemoveAfter,
            include_marker: false,
            case_sensitive: true,
        }],
        (Edit::Remove, Generalize::SamePlace) => vec![Action::Delete {
            skip,
            count: length,
            from_end,
        }],
        (Edit::ReplaceWith(replace), Generalize::SamePlace) => {
            let mut actions = vec![Action::Delete {
                skip,
                count: length,
                from_end,
            }];
            if !replace.is_empty() {
                actions.push(Action::AddText {
                    // Braces have a meaning in inserted text.
                    text: replace.replace('{', "{{").replace('}', "}}"),
                    position: if from_end {
                        Position::End
                    } else {
                        Position::FromStart(before)
                    },
                });
            }
            actions
        }
        (Edit::RemoveBefore, Generalize::SamePlace) => vec![Action::Delete {
            skip: 0,
            count: before,
            from_end: false,
        }],
        (Edit::RemoveAfter, Generalize::SamePlace) => vec![Action::Keep {
            skip: 0,
            count: before + length,
            from_end: false,
        }],
        // Keeping the same text would give every file the same name.
        (Edit::KeepOnly, _) => vec![Action::Keep {
            skip,
            count: length,
            from_end,
        }],
    };
    Some(
        actions
            .into_iter()
            .map(|action| Rule::on(target, action))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Metadata, NameInput, Pipeline};

    fn apply(rules: &[Rule], name: &str) -> String {
        let input = NameInput {
            name,
            is_dir: false,
            parents: &[],
            folder: 0,
            meta: &Metadata::default(),
        };
        Pipeline::compile(rules).unwrap().apply(&input, 0).unwrap()
    }

    /// Selects `text` in `name`, makes the edit and applies it to `other`.
    fn edited(name: &str, text: &str, edit: Edit, how: Generalize, other: &str) -> String {
        let start = name.find(text).unwrap();
        let rules = rules_for(name, false, start..start + text.len(), &edit, how).unwrap();
        apply(&rules, other)
    }

    #[test]
    fn half_a_character_selects_all_of_it() {
        let family = "👨‍👩‍👧";
        let name = format!("a{family}e\u{301}.txt");
        // Anywhere inside the emoji, even between two code units.
        for (from, to) in [(1, 5), (2, 3), (5, 1), (4, 1 + family.len())] {
            assert_eq!(picked_text(&name, from..to), family, "{from}..{to}");
        }
        // A letter and its combining accent stay together.
        let at = name.find('e').unwrap();
        assert_eq!(picked_text(&name, at..at + 1), "e\u{301}");
        assert_eq!(picked_text("中文名", 1..4), "中文");
        assert_eq!(picked_text("abc", 9..12), "");
    }

    #[test]
    fn same_text() {
        use Generalize::SameText;
        let name = "【活動】台南_IMG_01.jpg";
        assert_eq!(
            edited(name, "【活動】", Edit::Remove, SameText, "x【活動】y.jpg"),
            "xy.jpg"
        );
        let replace = Edit::ReplaceWith("照片$1{n}".into());
        assert_eq!(
            edited(name, "IMG", replace, SameText, "IMG_7.jpg"),
            "照片$1{n}_7.jpg"
        );
        assert_eq!(
            edited(name, "台南", Edit::RemoveBefore, SameText, "abc台南1.jpg"),
            "台南1.jpg"
        );
        assert_eq!(
            edited(name, "台南", Edit::RemoveAfter, SameText, "abc台南1.jpg"),
            "abc台南.jpg"
        );
        assert_eq!(
            edited(name, "台南", Edit::RemoveAfter, SameText, "其他.jpg"),
            "其他.jpg"
        );
    }

    #[test]
    fn same_place() {
        use Generalize::SamePlace;
        let name = "a👨‍👩‍👧_b1.jpg";
        assert_eq!(
            edited(name, "👨‍👩‍👧_", Edit::Remove, SamePlace, "1中2345.x"),
            "1345.x"
        );
        let braces = Edit::ReplaceWith("{x}".into());
        assert_eq!(edited(name, "_", braces, SamePlace, "abcde.x"), "ab{x}de.x");
        // At the end of one name means at the end of every name.
        assert_eq!(
            edited(name, "b1", Edit::Remove, SamePlace, "abcdefg.x"),
            "abcde.x"
        );
        assert_eq!(
            edited(
                name,
                "b1",
                Edit::ReplaceWith("Z".into()),
                SamePlace,
                "abcdefg.x"
            ),
            "abcdeZ.x"
        );
        assert_eq!(
            edited(name, "_", Edit::KeepOnly, SamePlace, "abcde.x"),
            "c.x"
        );
        assert_eq!(
            edited(name, "_", Edit::RemoveBefore, SamePlace, "abcde.x"),
            "cde.x"
        );
        assert_eq!(
            edited(name, "_", Edit::RemoveAfter, SamePlace, "abcde.x"),
            "abc.x"
        );
    }

    #[test]
    fn selections_in_and_across_the_extension() {
        use Generalize::SameText;
        assert_eq!(
            edited("a.jpg", "jp", Edit::Remove, SameText, "jp.jpg"),
            "jp.g"
        );
        assert_eq!(
            edited("a.jpg", "a.j", Edit::Remove, SameText, "ba.jpg"),
            "bpg"
        );
        assert_eq!(
            rules_for("a.jpg", false, 2..2, &Edit::Remove, SameText),
            None
        );
    }
}
