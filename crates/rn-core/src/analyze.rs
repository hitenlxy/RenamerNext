//! Looks at a list of names and suggests what could be tidied. A suggestion is
//! only a set of rules with its effect worked out; nothing is chosen here.

use std::collections::{HashMap, HashSet};

use unicode_segmentation::UnicodeSegmentation;

use crate::chinese::{ChineseVariant, has_simplified};
use crate::meta::Metadata;
use crate::pipeline::{NameInput, Pipeline, split_name};
use crate::rules::{Action, ExtensionMode, NormalForm, Occurrence, Rule};
use crate::tidy::{self, BracketKind};
use crate::width::WidthOptions;

/// A name to look at. `folder` tells apart names from different folders.
#[derive(Debug, Clone, Copy)]
pub struct NamedItem<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    pub folder: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    CommonPrefix(String),
    CommonSuffix(String),
    Brackets(BracketKind),
    CopyMarks,
    ShortcutMarks,
    WebAddresses,
    ExtraSpaces,
    RepeatedSeparators,
    /// Spaces and underscores used side by side.
    MixedSeparators,
    FullWidth,
    /// Letters stored apart from their accents, as macOS writes them.
    Decomposed,
    Simplified,
    LetterCase,
    /// Numbers of different lengths, which sort wrongly in many programs.
    UnevenNumbers(usize),
    ExtensionSpelling,
}

impl Finding {
    /// Whether accepting it takes text away that might mean something.
    pub fn removes_text(&self) -> bool {
        matches!(
            self,
            Finding::CommonPrefix(_)
                | Finding::CommonSuffix(_)
                | Finding::Brackets(_)
                | Finding::CopyMarks
                | Finding::ShortcutMarks
                | Finding::WebAddresses
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub finding: Finding,
    pub rules: Vec<Rule>,
    /// How many of the names it would change.
    pub count: usize,
    /// Names before and after, a few of them.
    pub examples: Vec<(String, String)>,
}

/// Something worth knowing that no rule can settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Numbers absent from an otherwise continuous series, e.g. of `IMG_#`.
    MissingNumbers { series: String, missing: Vec<u64> },
    /// Names in one folder that differ only in width, case, spaces or a copy
    /// mark. Cleaning them up could make them collide.
    Similar { groups: usize, example: Vec<String> },
    /// The same name in several folders.
    Repeated { groups: usize, example: String },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Analysis {
    pub names: usize,
    pub suggestions: Vec<Suggestion>,
    pub notes: Vec<Note>,
}

const EXAMPLES: usize = 3;
/// Share of the names an affix must have to be called common.
const COMMON: f64 = 0.6;

/// `keep_going` is asked now and then; once it says no the result is empty.
pub fn analyze(items: &[NamedItem<'_>], keep_going: &dyn Fn() -> bool) -> Analysis {
    let mut analysis = Analysis {
        names: items.len(),
        ..Analysis::default()
    };
    let stems: Vec<&str> = items
        .iter()
        .map(|i| split_name(i.name, i.is_dir).0)
        .collect();
    for (finding, actions) in candidates(items, &stems) {
        if !keep_going() {
            return Analysis::default();
        }
        let rules: Vec<Rule> = actions.into_iter().map(Rule::new).collect();
        let (count, examples) = effect(&rules, items);
        if count > 0 {
            analysis.suggestions.push(Suggestion {
                finding,
                rules,
                count,
                examples,
            });
        }
    }
    if !keep_going() {
        return Analysis::default();
    }
    analysis.notes = notes(items, &stems);
    analysis
}

/// What the rules do to the names, by actually applying them.
fn effect(rules: &[Rule], items: &[NamedItem<'_>]) -> (usize, Vec<(String, String)>) {
    let Ok(pipeline) = Pipeline::compile(rules) else {
        return (0, Vec::new());
    };
    let meta = Metadata::default();
    let mut count = 0;
    let mut examples = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let input = NameInput {
            name: item.name,
            is_dir: item.is_dir,
            parents: &[],
            folder: 0,
            meta: &meta,
        };
        let result = pipeline.apply(&input, index);
        if let Ok(new) = result
            && new != item.name
        {
            count += 1;
            if examples.len() < EXAMPLES {
                examples.push((item.name.to_string(), new));
            }
        }
    }
    (count, examples)
}

fn cleanup(set: impl FnOnce(&mut [bool; 6])) -> Action {
    let mut f = [false; 6];
    set(&mut f);
    Action::Cleanup {
        trim: f[0],
        collapse_spaces: f[1],
        remove_copy_suffix: f[2],
        remove_shortcut_suffix: f[3],
        remove_urls: f[4],
        collapse_separators: f[5],
    }
}

/// Rules that might apply. Those that change nothing are dropped later.
fn candidates(items: &[NamedItem<'_>], stems: &[&str]) -> Vec<(Finding, Vec<Action>)> {
    let mut found = Vec::new();
    let affix = |prefix: String, suffix: String| Action::RemoveAffix {
        prefix,
        suffix,
        case_sensitive: true,
    };
    let any = |test: &dyn Fn(&str) -> bool| stems.iter().any(|s| test(s));

    if any(&|s| s.contains(is_space)) {
        found.push((
            Finding::ExtraSpaces,
            vec![cleanup(|f| (f[0], f[1]) = (true, true))],
        ));
    }
    if any(&|s| s.contains(['(', '（', '-'])) {
        found.push((Finding::CopyMarks, vec![cleanup(|f| f[2] = true)]));
        found.push((Finding::ShortcutMarks, vec![cleanup(|f| f[3] = true)]));
    }
    if any(&|s| s.contains('.')) {
        found.push((Finding::WebAddresses, vec![cleanup(|f| f[4] = true)]));
    }
    if let Some(prefix) = common_affix(stems, false) {
        let action = affix(prefix.clone(), String::new());
        found.push((Finding::CommonPrefix(prefix), vec![action]));
    }
    if let Some(suffix) = common_affix(stems, true) {
        let action = affix(String::new(), suffix.clone());
        found.push((Finding::CommonSuffix(suffix), vec![action]));
    }
    for kind in [
        BracketKind::Round,
        BracketKind::Square,
        BracketKind::Curly,
        BracketKind::Corner,
    ] {
        // Copy marks such as "(2)" have a suggestion of their own.
        let holds = |s: &str| {
            let s = tidy::remove_copy_marks(s);
            !tidy::bracket_pairs(&s, &|k| k == kind).is_empty()
        };
        if any(&holds) {
            let action = Action::Brackets {
                round: kind == BracketKind::Round,
                square: kind == BracketKind::Square,
                curly: kind == BracketKind::Curly,
                corner: kind == BracketKind::Corner,
                keep_content: false,
            };
            found.push((Finding::Brackets(kind), vec![action]));
        }
    }
    if any(&|s| tidy::collapse_separators(s) != s) {
        found.push((Finding::RepeatedSeparators, vec![cleanup(|f| f[5] = true)]));
    }
    let (spaced, underscored) = (any(&|s| s.contains(' ')), any(&|s| s.contains('_')));
    if spaced && underscored {
        found.push((
            Finding::MixedSeparators,
            vec![Action::Separators {
                space: true,
                underscore: true,
                hyphen: false,
                dot: false,
                to: "_".into(),
            }],
        ));
    }
    if any(&|s| s.contains(|c| ('\u{FF01}'..='\u{FF5E}').contains(&c) || c == '\u{3000}')) {
        found.push((
            Finding::FullWidth,
            vec![Action::Width {
                to_full: false,
                options: WidthOptions::default(),
            }],
        ));
    }
    if any(&|s| !s.is_ascii()) {
        found.push((
            Finding::Decomposed,
            vec![Action::Normalize {
                form: NormalForm::Nfc,
            }],
        ));
        if any(&has_simplified) {
            found.push((
                Finding::Simplified,
                vec![Action::Chinese {
                    to: ChineseVariant::Taiwan,
                }],
            ));
        }
    }
    if mixed_case(stems) {
        found.push((
            Finding::LetterCase,
            vec![Action::Case {
                mode: crate::case::CaseMode::Lower,
            }],
        ));
    }
    if let Some(width) = uneven_numbers(stems) {
        found.push((
            Finding::UnevenNumbers(width),
            vec![Action::PadNumbers {
                width,
                occurrence: Occurrence::Last,
            }],
        ));
    }
    if uneven_extensions(items) {
        found.push((
            Finding::ExtensionSpelling,
            vec![Action::Extension {
                mode: ExtensionMode::Unify,
                value: String::new(),
            }],
        ));
    }
    found
}

fn is_space(c: char) -> bool {
    c == ' ' || c == '\u{3000}'
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Joint,
    Digit,
    Letter,
    Bracket,
}

fn class(character: &str) -> Class {
    match character.chars().next() {
        Some(' ' | '\u{3000}' | '_' | '-' | '.' | '＿' | '－' | '~' | '+' | '#') => Class::Joint,
        Some('(' | ')' | '[' | ']' | '（' | '）' | '【' | '】' | '{' | '}' | '「' | '」') => {
            Class::Bracket
        }
        Some(c) if c.is_numeric() => Class::Digit,
        _ => Class::Letter,
    }
}

/// Text that most names start (or end) with, cut where a word ends: from
/// IMG_0001 and IMG_0002 it is `IMG_`, not `IMG_000`.
fn common_affix(stems: &[&str], at_end: bool) -> Option<String> {
    if stems.len() < 2 {
        return None;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for stem in stems {
        for affix in affixes(stem, at_end) {
            *counts.entry(affix).or_default() += 1;
        }
    }
    let needed = ((stems.len() as f64 * COMMON).ceil() as usize).max(2);
    let (affix, _) = counts
        .into_iter()
        .filter(|(_, count)| *count >= needed)
        // The most widespread; of those, the longest. The text itself decides
        // between equals so that the answer never varies.
        .max_by(|(a, m), (b, n)| (m, a.len(), a).cmp(&(n, b.len(), b)))?;
    Some(affix.to_string())
}

/// Up to twelve affixes of a stem that end at the edge of a word.
fn affixes(stem: &str, at_end: bool) -> Vec<&str> {
    let characters: Vec<(usize, &str)> = stem.grapheme_indices(true).collect();
    let classes: Vec<Class> = characters.iter().map(|(_, c)| class(c)).collect();
    let mut found = Vec::new();
    let mut edges: Vec<usize> = (1..characters.len())
        .filter(|&i| {
            let (left, right) = (classes[i - 1], classes[i]);
            if at_end {
                // The suffix starts with its separator.
                left != right && left != Class::Joint
            } else {
                // The prefix takes its separator along.
                left != right && right != Class::Joint
            }
        })
        .collect();
    if at_end {
        edges.reverse();
    }
    for i in edges.into_iter().take(12) {
        let at = characters[i].0;
        let (affix, own) = if at_end {
            (&stem[at..], &classes[i..])
        } else {
            (&stem[..at], &classes[..i])
        };
        // Numbers and separators alone are hardly a name, and brackets have
        // their own suggestion.
        let words = own.contains(&Class::Letter);
        let bracketed = own.contains(&Class::Bracket);
        if words && !bracketed && !(at_end && tidy::has_copy_mark(stem)) {
            found.push(affix);
        }
    }
    found
}

/// Whether one word is written in different cases, as in `Photo` and `photo`.
fn mixed_case(stems: &[&str]) -> bool {
    let mut seen: HashMap<String, &str> = HashMap::new();
    for stem in stems {
        for word in stem.split(|c: char| !c.is_ascii_alphabetic()) {
            if word.len() < 2 {
                continue;
            }
            match seen.get(&word.to_ascii_lowercase()) {
                Some(first) if *first != word => return true,
                Some(_) => {}
                None => {
                    seen.insert(word.to_ascii_lowercase(), word);
                }
            }
        }
    }
    false
}

/// The numbers of names that differ only in their last number, by the text
/// around it.
fn series<'a>(stems: &[&'a str]) -> HashMap<(&'a str, &'a str), Vec<(usize, u64)>> {
    let mut found: HashMap<(&str, &str), Vec<(usize, u64)>> = HashMap::new();
    for stem in stems {
        let Some(range) = tidy::numbers(stem).pop() else {
            continue;
        };
        if let Ok(value) = stem[range.clone()].parse::<u64>() {
            found
                .entry((&stem[..range.start], &stem[range.end..]))
                .or_default()
                .push((range.len(), value));
        }
    }
    found.retain(|_, numbers| numbers.len() > 1);
    found
}

fn uneven_numbers(stems: &[&str]) -> Option<usize> {
    series(stems)
        .into_values()
        .filter_map(|numbers| {
            let widest = numbers.iter().map(|(w, _)| *w).max()?;
            let narrowest = numbers.iter().map(|(w, _)| *w).min()?;
            (narrowest < widest && widest <= 6).then_some(widest)
        })
        .max()
}

fn uneven_extensions(items: &[NamedItem<'_>]) -> bool {
    let mut spellings: HashMap<String, &str> = HashMap::new();
    for item in items {
        let Some(extension) = split_name(item.name, item.is_dir).1 else {
            continue;
        };
        let usual = tidy::unify_extension(extension);
        if usual != extension {
            return true;
        }
        spellings.insert(usual, extension);
    }
    false
}

/// What is left of a name when everything that is easily overlooked is gone.
fn essence(item: &NamedItem<'_>) -> String {
    use unicode_normalization::UnicodeNormalization;
    let (stem, extension) = split_name(item.name, item.is_dir);
    let stem: String = tidy::remove_copy_marks(stem).nfkc().collect();
    let mut key: String = stem
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    if let Some(extension) = extension {
        key.push('.');
        key.push_str(&tidy::unify_extension(extension));
    }
    key
}

const MISSING_SHOWN: usize = 20;

fn notes(items: &[NamedItem<'_>], stems: &[&str]) -> Vec<Note> {
    let mut notes = Vec::new();

    let mut gaps: Vec<Note> = series(stems)
        .into_iter()
        .filter_map(|((before, after), numbers)| {
            let present: HashSet<u64> = numbers.iter().map(|(_, n)| *n).collect();
            let (low, high) = (*present.iter().min()?, *present.iter().max()?);
            // Far more gaps than numbers means it is no series at all.
            let span = high - low + 1;
            if present.len() < 3 || span > present.len() as u64 * 2 {
                return None;
            }
            let missing: Vec<u64> = (low..=high)
                .filter(|n| !present.contains(n))
                .take(MISSING_SHOWN)
                .collect();
            (!missing.is_empty()).then(|| Note::MissingNumbers {
                series: format!("{before}#{after}"),
                missing,
            })
        })
        .collect();
    gaps.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
    notes.extend(gaps.into_iter().take(3));

    let mut similar: HashMap<(usize, String), Vec<&str>> = HashMap::new();
    let mut repeated: HashMap<String, Vec<&NamedItem<'_>>> = HashMap::new();
    for item in items {
        similar
            .entry((item.folder, essence(item)))
            .or_default()
            .push(item.name);
        repeated
            .entry(item.name.to_lowercase())
            .or_default()
            .push(item);
    }
    let mut groups: Vec<Vec<&str>> = similar.into_values().filter(|g| g.len() > 1).collect();
    groups.sort();
    if let Some(first) = groups.first() {
        notes.push(Note::Similar {
            groups: groups.len(),
            example: first.iter().take(3).map(|n| n.to_string()).collect(),
        });
    }
    let mut groups: Vec<&str> = repeated
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|g| g[0].name)
        .collect();
    groups.sort();
    if let Some(first) = groups.first() {
        notes.push(Note::Repeated {
            groups: groups.len(),
            example: first.to_string(),
        });
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(names: &[&str]) -> Analysis {
        let items: Vec<NamedItem<'_>> = names
            .iter()
            .map(|name| NamedItem {
                name,
                is_dir: false,
                folder: 0,
            })
            .collect();
        analyze(&items, &|| true)
    }

    fn suggestion(analysis: &Analysis, finding: &Finding) -> Option<(usize, String)> {
        analysis
            .suggestions
            .iter()
            .find(|s| s.finding == *finding)
            .map(|s| (s.count, s.examples[0].1.clone()))
    }

    #[test]
    fn affixes_end_at_words() {
        let photos = look(&["IMG_0001.jpg", "IMG_0002.jpg", "IMG_0013.jpg", "note.jpg"]);
        assert_eq!(
            suggestion(&photos, &Finding::CommonPrefix("IMG_".into())),
            Some((3, "0001.jpg".into()))
        );
        let reports = look(&["甲案_定稿.docx", "乙案_定稿.docx", "丙案_定稿.docx"]);
        assert_eq!(
            suggestion(&reports, &Finding::CommonSuffix("_定稿".into())),
            Some((3, "甲案.docx".into()))
        );
        // Shared digits are not a common text, and one name shares nothing.
        assert!(look(&["2024_a.x", "2024_b.x"]).suggestions.is_empty());
        assert!(look(&["IMG_1.jpg"]).suggestions.is_empty());
    }

    #[test]
    fn marks_brackets_and_addresses() {
        let found = look(&[
            "[字幕組] 影片 01.mp4",
            "報告 - 複製.docx",
            "報告 (2).docx",
            "記事 - 捷徑.lnk",
            "www.example.com_歌.mp3",
        ]);
        let result = |f| suggestion(&found, &f);
        assert_eq!(
            result(Finding::Brackets(BracketKind::Square)),
            Some((1, "影片 01.mp4".into()))
        );
        assert_eq!(result(Finding::Brackets(BracketKind::Round)), None);
        assert_eq!(result(Finding::CopyMarks), Some((2, "報告.docx".into())));
        assert_eq!(result(Finding::ShortcutMarks), Some((1, "記事.lnk".into())));
        assert_eq!(result(Finding::WebAddresses), Some((1, "歌.mp3".into())));
        assert!(found.suggestions.iter().all(|s| s.count > 0));
        // Cleaning up would make two names equal.
        assert!(found.notes.iter().any(|n| matches!(
            n,
            Note::Similar { groups: 1, example } if example.len() == 2
        )));
    }

    #[test]
    fn spaces_widths_scripts_and_letters() {
        let found = look(&[
            " a  b.txt",
            "c_d__e.txt",
            "ＡＢＣ　１.txt",
            "会议记录.txt",
            "Cafe\u{301}.txt",
            "Photo x.txt",
            "photo y.txt",
        ]);
        let result = |f| suggestion(&found, &f);
        assert_eq!(result(Finding::ExtraSpaces), Some((1, "a b.txt".into())));
        assert_eq!(
            result(Finding::RepeatedSeparators),
            Some((1, "c_d_e.txt".into()))
        );
        assert!(result(Finding::MixedSeparators).is_some());
        assert_eq!(result(Finding::FullWidth), Some((1, "ABC 1.txt".into())));
        assert_eq!(
            result(Finding::Simplified),
            Some((1, "會議記錄.txt".into()))
        );
        assert_eq!(
            result(Finding::Decomposed),
            Some((1, "Caf\u{e9}.txt".into()))
        );
        assert!(result(Finding::LetterCase).is_some());
    }

    #[test]
    fn numbers_and_extensions() {
        let found = look(&[
            "第1話.mkv",
            "第2話.mkv",
            "第10話.MKV",
            "第4話.mkv",
            "a.jpeg",
        ]);
        assert_eq!(
            suggestion(&found, &Finding::UnevenNumbers(2)),
            Some((3, "第01話.mkv".into()))
        );
        assert_eq!(
            suggestion(&found, &Finding::ExtensionSpelling).map(|s| s.0),
            Some(2)
        );
        let gaps = look(&["a_01.x", "a_02.x", "a_04.x", "a_05.x"]);
        assert_eq!(
            gaps.notes,
            [Note::MissingNumbers {
                series: "a_#".into(),
                missing: vec![3]
            }]
        );
    }

    #[test]
    fn the_same_name_in_two_folders() {
        let item = |folder| NamedItem {
            name: "封面.jpg",
            is_dir: false,
            folder,
        };
        let found = analyze(&[item(0), item(1)], &|| true);
        assert_eq!(
            found.notes,
            [Note::Repeated {
                groups: 1,
                example: "封面.jpg".into()
            }]
        );
        assert_eq!(analyze(&[item(0), item(1)], &|| false), Analysis::default());
    }

    #[test]
    fn tidy_names_need_nothing() {
        let found = look(&["甲.txt", "乙.txt", "丙.pdf"]);
        assert_eq!(found.names, 3);
        assert!(found.suggestions.is_empty() && found.notes.is_empty());
    }
}
