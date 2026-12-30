//! Works out rules from names the user has written by hand. Everything found is
//! a guess: it reproduces the names given, and the user chooses what is meant.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::case::CaseMode;
use crate::chinese::ChineseVariant;
use crate::numbering::Numbering;
use crate::pick::{Edit, Generalize, rules_for};
use crate::pipeline::{NameInput, Pipeline, split_name};
use crate::rules::{Action, ExtensionMode, NormalForm, Occurrence, Position, Rule};
use crate::template::{
    Block, Counter, DateSource, ImageField, format_date, sanitise_value, template_source,
};
use crate::tidy;
use crate::width::WidthOptions;

/// A name and what the user wants it to be.
#[derive(Clone, Copy)]
pub struct Example<'a> {
    pub input: NameInput<'a>,
    /// Its place among all items, and among those of its folder.
    pub index: usize,
    pub folder_index: usize,
    pub new: &'a str,
}

/// The most guesses worth comparing.
const GUESSES: usize = 24;
/// How many combinations are tried before giving up.
const TRIES: usize = 1500;
/// How many ways to read a name are followed at once.
const READINGS: usize = 16;

/// Actions and how far-fetched they are.
type Made = (Vec<Action>, f32);

/// Rule lists that turn every example into the name wanted, the most likely
/// first.
pub fn infer(examples: &[Example<'_>]) -> Vec<Vec<Rule>> {
    let mut made: Vec<(Vec<Rule>, f32)> = Vec::new();
    for example in examples
        .iter()
        .filter(|e| e.new != e.input.name && !e.new.trim().is_empty())
        .take(3)
    {
        made.extend(explain(example, examples));
    }
    made.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    let mut found: Vec<Vec<Rule>> = Vec::new();
    for (rules, _) in made.into_iter().take(TRIES) {
        if !found.contains(&rules) && agrees(&rules, examples) {
            found.push(rules);
            if found.len() == GUESSES {
                break;
            }
        }
    }
    found
}

fn agrees(rules: &[Rule], examples: &[Example<'_>]) -> bool {
    Pipeline::compile(rules).is_ok_and(|pipeline| {
        examples.iter().all(|e| {
            pipeline
                .apply_at(&e.input, e.index, e.folder_index)
                .is_ok_and(|name| name == e.new)
        })
    })
}

/// Everything a piece of a new name may come from besides the old name.
struct Facts<'a> {
    input: NameInput<'a>,
    /// Values of the item with the token that stands for them.
    values: Vec<(String, Block, f32)>,
    counters: Vec<Turn>,
}

/// Where the item stands, and by how much numbers may grow from one to the next.
struct Turn {
    index: i64,
    per_folder: bool,
    steps: Vec<i64>,
}

const DATE_FORMATS: [(&str, f32); 15] = [
    ("%Y%m%d_%H%M%S", 0.4),
    ("%Y-%m-%d_%H%M%S", 0.4),
    ("%Y%m%d", 0.5),
    ("%Y-%m-%d", 0.5),
    ("%Y_%m_%d", 0.5),
    ("%Y.%m.%d", 0.5),
    ("%Y年%m月%d日", 0.5),
    ("%y%m%d", 0.9),
    ("%Y%m", 0.9),
    ("%Y-%m", 0.9),
    ("%Y年%m月", 0.9),
    ("%m%d", 1.2),
    ("%m-%d", 1.0),
    ("%H%M%S", 1.0),
    ("%Y", 1.3),
];

impl<'a> Facts<'a> {
    fn of(example: &Example<'a>, all: &[Example<'_>]) -> Facts<'a> {
        let input = example.input;
        let meta = input.meta;
        let mut values = Vec::new();
        let dates = [
            (
                DateSource::Taken,
                meta.exif.as_ref().and_then(|e| e.taken),
                0.0,
            ),
            (DateSource::Modified, meta.modified, 0.1),
            (DateSource::Created, meta.created, 0.2),
        ];
        for (source, date, cost) in dates {
            let Some(date) = date else { continue };
            for (format, own) in DATE_FORMATS {
                if let Some(text) = format_date(date, format) {
                    values.push((text, Block::Date(source, format.into()), own + cost));
                }
            }
        }
        for (at, name) in input.parents.iter().enumerate().take(3) {
            values.push((name.clone(), Block::Parent(at + 1), 0.6 + 0.2 * at as f32));
        }
        if let Some((width, height)) = meta.image {
            let size = format!("{width}x{height}");
            values.push((size, Block::Image(ImageField::Size), 0.6));
        }
        if let Some(id3) = &meta.id3 {
            use crate::template::Id3Field;
            for (field, value) in [
                (Id3Field::Title, &id3.title),
                (Id3Field::Artist, &id3.artist),
                (Id3Field::Album, &id3.album),
            ] {
                if let Some(value) = value.as_deref().and_then(sanitise_value) {
                    values.push((value, Block::Id3(field), 0.6));
                }
            }
        }
        if let Some(model) = meta.exif.as_ref().and_then(|e| e.model.as_deref())
            && let Some(model) = sanitise_value(model)
        {
            let block = Block::Exif(crate::template::ExifField::Model);
            values.push((model, block, 0.7));
        }
        values.retain(|(text, ..)| !text.is_empty());

        let numbers = |e: &Example<'_>| -> Vec<i64> {
            let stem = split_name(e.new, e.input.is_dir).0;
            tidy::numbers(stem)
                .into_iter()
                .filter_map(|r| stem[r].parse().ok())
                .collect()
        };
        let own = numbers(example);
        let turn = |per_folder: bool| {
            let place = |e: &Example<'_>| if per_folder { e.folder_index } else { e.index } as i64;
            let mut steps = vec![1];
            for other in all {
                let apart = place(other) - place(example);
                if apart == 0 || (per_folder && other.input.folder != input.folder) {
                    continue;
                }
                let theirs = numbers(other);
                let aligned = own.iter().zip(&theirs);
                let from_end = own.iter().rev().zip(theirs.iter().rev());
                for (mine, other) in aligned.chain(from_end) {
                    let difference = other - mine;
                    if difference != 0 && difference % apart == 0 {
                        steps.push(difference / apart);
                    }
                }
            }
            steps.sort_unstable();
            steps.dedup();
            Turn {
                index: place(example),
                per_folder,
                steps,
            }
        };
        Facts {
            input,
            values,
            counters: vec![turn(false), turn(true)],
        }
    }

    /// Counters that show `text` when it is this item's turn.
    fn counters(&self, text: &str) -> Vec<(Counter, f32)> {
        let Ok(value) = text.parse::<i64>() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for turn in &self.counters {
            for &step in &turn.steps {
                let Some(start) = step
                    .checked_mul(turn.index)
                    .and_then(|s| value.checked_sub(s))
                    .filter(|start| *start >= 0)
                else {
                    continue;
                };
                let filled = text.starts_with('0') && text.len() > 1;
                let mut cost = match (filled, start) {
                    _ if text.len() > 6 => 4.0,
                    _ if is_year(text) => 3.0,
                    (true, 0 | 1) => 0.6,
                    (false, 0 | 1) => 0.8,
                    // More likely a number the name had before.
                    (true, _) => 1.9,
                    (false, _) => 2.0,
                };
                if turn.per_folder {
                    cost += 0.2;
                }
                if step != 1 {
                    // Worth believing: another example shows it.
                    cost -= 0.1;
                }
                let widths = if filled || text.len() == 1 {
                    vec![text.len()]
                } else {
                    vec![1, text.len()]
                };
                for width in widths {
                    let counter = Counter {
                        per_folder: turn.per_folder,
                        width,
                        start,
                        step,
                        ..Counter::default()
                    };
                    found.push((counter, cost));
                }
            }
        }
        found
    }
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && (text.starts_with("19") || text.starts_with("20"))
}

/// All explanations of one example, right or wrong for the others.
fn explain(example: &Example<'_>, all: &[Example<'_>]) -> Vec<(Vec<Rule>, f32)> {
    let facts = Facts::of(example, all);
    let (old, old_extension) = split_name(example.input.name, example.input.is_dir);
    let (new, new_extension) = split_name(example.new, example.input.is_dir);
    let extensions = extension_rules(old_extension, new_extension);
    let mut stems: Vec<Made> = Vec::new();
    if old == new {
        stems.push((Vec::new(), 0.0));
    } else {
        for (actions, cost, first) in library() {
            let Some(result) = after(&actions, old, &facts.input) else {
                continue;
            };
            if result == new {
                stems.push((actions, cost));
            } else if first && result != old {
                // Something tidied, and something else besides.
                for (more, extra) in rename(&result, new, &facts) {
                    let mut both = actions.clone();
                    both.extend(more);
                    stems.push((both, cost + 1.0 + extra));
                }
            }
        }
        stems.extend(rename(old, new, &facts));
    }
    stems.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    stems.truncate(TRIES);
    let mut made = Vec::new();
    for (actions, cost) in stems {
        for (rule, extra) in &extensions {
            let mut rules: Vec<Rule> = actions.iter().cloned().map(Rule::new).collect();
            rules.extend(rule.clone());
            if !rules.is_empty() {
                made.push((rules, cost + extra));
            }
        }
    }
    made
}

fn extension_rules(old: Option<&str>, new: Option<&str>) -> Vec<(Option<Rule>, f32)> {
    let rule = |mode, value: &str| {
        let value = value.to_string();
        Some(Rule::new(Action::Extension { mode, value }))
    };
    match (old, new) {
        (None, None) => vec![(None, 0.0)],
        (Some(_), None) => vec![(rule(ExtensionMode::Remove, ""), 0.5)],
        (None, Some(new)) => vec![(rule(ExtensionMode::Append, new), 0.5)],
        (Some(old), Some(new)) if old == new => vec![(None, 0.0)],
        (Some(old), Some(new)) => {
            let mut found = Vec::new();
            if old.to_lowercase() == new {
                found.push((rule(ExtensionMode::Lower, ""), 0.3));
            }
            if old.to_uppercase() == new {
                found.push((rule(ExtensionMode::Upper, ""), 0.3));
            }
            if tidy::unify_extension(old) == new {
                found.push((rule(ExtensionMode::Unify, ""), 0.4));
            }
            found.push((rule(ExtensionMode::Replace, new), 1.0));
            found
        }
    }
}

/// The stem after some actions.
fn after(actions: &[Action], stem: &str, input: &NameInput<'_>) -> Option<String> {
    let rules: Vec<Rule> = actions.iter().cloned().map(Rule::new).collect();
    // A folder's name is all stem.
    let input = NameInput {
        name: stem,
        is_dir: true,
        ..*input
    };
    Pipeline::compile(&rules).ok()?.apply(&input, 0).ok()
}

/// Ready-made changes, how far-fetched each is, and whether another change may
/// follow it.
fn library() -> Vec<(Vec<Action>, f32, bool)> {
    let mut found: Vec<(Vec<Action>, f32, bool)> = Vec::new();
    let mut add = |action: Action, cost: f32, first: bool| found.push((vec![action], cost, first));
    let cleanup = |f: [bool; 6]| Action::Cleanup {
        trim: f[0],
        collapse_spaces: f[1],
        remove_copy_suffix: f[2],
        remove_shortcut_suffix: f[3],
        remove_urls: f[4],
        collapse_separators: f[5],
    };
    const N: bool = false;
    const Y: bool = true;
    add(cleanup([Y, Y, N, N, N, N]), 0.7, true);
    add(cleanup([N, N, Y, N, N, N]), 0.7, true);
    add(cleanup([N, N, N, Y, N, N]), 0.7, true);
    add(cleanup([N, N, N, N, Y, N]), 0.7, true);
    add(cleanup([N, N, N, N, N, Y]), 0.7, true);
    add(cleanup([Y, Y, Y, Y, Y, Y]), 1.2, true);
    for mode in [
        CaseMode::Lower,
        CaseMode::Upper,
        CaseMode::Title,
        CaseMode::Sentence,
    ] {
        add(Action::Case { mode }, 0.8, mode == CaseMode::Lower);
    }
    for to_full in [false, true] {
        let options = WidthOptions::default();
        add(Action::Width { to_full, options }, 0.8, !to_full);
    }
    for (to, cost) in [
        (ChineseVariant::Taiwan, 0.8),
        (ChineseVariant::TaiwanPhrases, 0.9),
        (ChineseVariant::Simplified, 0.8),
    ] {
        add(Action::Chinese { to }, cost, to == ChineseVariant::Taiwan);
    }
    for (form, cost) in [(NormalForm::Nfc, 0.8), (NormalForm::Nfkc, 0.9)] {
        add(Action::Normalize { form }, cost, false);
    }
    for kinds in [
        [Y, N, N, N],
        [N, Y, N, N],
        [N, N, Y, N],
        [N, N, N, Y],
        [Y, Y, Y, Y],
    ] {
        for keep_content in [false, true] {
            let several = kinds == [Y, Y, Y, Y];
            let brackets = Action::Brackets {
                round: kinds[0],
                square: kinds[1],
                curly: kinds[2],
                corner: kinds[3],
                keep_content,
            };
            let cost = if several { 1.0 } else { 0.7 };
            add(brackets, cost, !keep_content);
        }
    }
    for (start, end) in [(true, false), (false, true), (true, true)] {
        for separators in [false, true] {
            let digits = Action::TrimDigits {
                start,
                end,
                separators,
            };
            add(digits, if start && end { 1.0 } else { 0.8 }, false);
        }
    }
    for (space, underscore, hyphen, dot, cost) in [
        (Y, N, N, N, 0.8),
        (N, Y, N, N, 0.8),
        (N, N, Y, N, 0.8),
        (N, N, N, Y, 0.8),
        (Y, Y, N, N, 0.9),
        (Y, Y, Y, N, 1.0),
        (Y, Y, Y, Y, 1.1),
    ] {
        for to in ["_", "-", " ", ""] {
            let to = to.to_string();
            let separators = Action::Separators {
                space,
                underscore,
                hyphen,
                dot,
                to,
            };
            add(separators, cost, false);
        }
    }
    for width in 2..=4 {
        for (occurrence, cost) in [
            (Occurrence::Last, 0.8),
            (Occurrence::First, 0.85),
            (Occurrence::All, 0.9),
        ] {
            add(Action::PadNumbers { width, occurrence }, cost, false);
        }
    }
    found
}

/// Ways to turn one stem into another that need more than a ready-made change.
fn rename(old: &str, new: &str, facts: &Facts<'_>) -> Vec<Made> {
    let mut found = edits(old, new);
    found.extend(insertions(old, new, facts));
    let tokens = tokens(old);
    for (pieces, cost) in readings(new, Some((old, &tokens)), facts) {
        for (actions, extra) in build(old, &tokens, &pieces, facts) {
            found.push((actions, cost + extra));
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Digits,
    Latin,
    /// Chinese and all other letters.
    Other,
    /// Separators, brackets, emoji. Each is a token of its own.
    Mark,
}

#[derive(Debug, Clone)]
struct Token {
    range: Range<usize>,
    kind: Kind,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut found: Vec<Token> = Vec::new();
    for (at, character) in text.grapheme_indices(true) {
        let kind = match character.chars().next() {
            Some(c) if c.is_ascii_digit() => Kind::Digits,
            Some(c) if c.is_ascii_alphabetic() => Kind::Latin,
            Some(c) if c.is_alphanumeric() => Kind::Other,
            _ => Kind::Mark,
        };
        let end = at + character.len();
        match found.last_mut() {
            Some(last) if last.kind == kind && kind != Kind::Mark => last.range.end = end,
            _ => found.push(Token {
                range: at..end,
                kind,
            }),
        }
    }
    found
}

/// What stands before and after the part in which two names differ.
fn difference(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let a: Vec<&str> = old.graphemes(true).collect();
    let b: Vec<&str> = new.graphemes(true).collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let start: usize = a[..head].iter().map(|c| c.len()).sum();
    let end: usize = a[a.len() - tail..].iter().map(|c| c.len()).sum();
    (start..old.len() - end, start..new.len() - end)
}

/// Widens the difference to whole words and numbers of the old name.
fn widened(
    old: &str,
    (mut was, mut is): (Range<usize>, Range<usize>),
) -> (Range<usize>, Range<usize>) {
    for token in tokens(old) {
        let Range { start, end } = token.range;
        if start < was.start && was.start < end {
            let by = was.start - start;
            was.start -= by;
            is.start -= by;
        }
        if start < was.end && was.end < end {
            let by = end - was.end;
            was.end += by;
            is.end += by;
        }
    }
    (was, is)
}

/// Whether the range starts or ends in the middle of a number.
fn splits_number(text: &str, range: &Range<usize>) -> bool {
    tokens(text).iter().any(|t| {
        let inside = |at| t.range.start < at && at < t.range.end;
        t.kind == Kind::Digits && (inside(range.start) || inside(range.end))
    })
}

fn has_digit(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
}

/// Removes, replaces or inserts fixed text in one place.
fn edits(old: &str, new: &str) -> Vec<Made> {
    let mut found: Vec<Made> = Vec::new();
    let narrow = difference(old, new);
    let wide = widened(old, narrow.clone());
    let mut spans = vec![narrow];
    if wide != spans[0] {
        spans.push(wide);
    }
    for (was, is) in spans {
        let halved = splits_number(old, &was) || splits_number(new, &is);
        let (gone, come) = (&old[was.clone()], &new[is]);
        // Numbers differ from name to name, so one of them is rarely the point.
        let mut place = if halved { 3.0 } else { 0.0 };
        if has_digit(come) {
            place += 2.5;
        }
        if gone.len() == old.len() {
            place += 5.0;
        }
        // Counting characters does not care which digits they are.
        let extra = place + if has_digit(gone) { 2.0 } else { 0.0 };
        if gone.is_empty() {
            insert_text(old, was.start, come, extra, &mut found);
            continue;
        }
        let edit = if come.is_empty() {
            Edit::Remove
        } else {
            Edit::ReplaceWith(come.to_string())
        };
        for (how, cost) in [
            (Generalize::SameText, 1.0 + extra),
            (Generalize::SamePlace, 1.6 + place),
        ] {
            if let Some(rules) = rules_for(old, true, was.clone(), &edit, how) {
                found.push((rules.into_iter().map(|r| r.action).collect(), cost));
            }
        }
        if come.is_empty() {
            cuts(old, was, extra, &mut found);
        }
    }
    found
}

fn insert_text(old: &str, at: usize, text: &str, extra: f32, found: &mut Vec<Made>) {
    let count = |t: &str| t.graphemes(true).count();
    let source = Block::Text(text.to_string()).source();
    let mut add = |position, cost: f32| {
        let text = source.clone();
        found.push((vec![Action::AddText { text, position }], cost + extra));
    };
    if at == 0 {
        add(Position::Start, 0.8);
    } else if at == old.len() {
        add(Position::End, 0.8);
    } else {
        add(Position::FromStart(count(&old[..at])), 1.5);
        add(Position::FromEnd(count(&old[at..])), 1.6);
        // Next to the word before or after it.
        let all = tokens(old);
        let before = all.iter().find(|t| t.range.end == at);
        let behind = all.iter().find(|t| t.range.start == at);
        for (token, first) in [(before, true), (behind, false)] {
            let Some(token) = token.filter(|t| t.kind != Kind::Digits) else {
                continue;
            };
            let find = old[token.range.clone()].to_string();
            let replace = if first {
                format!("{find}{text}")
            } else {
                format!("{text}{find}")
            };
            let action = Action::Replace {
                find,
                replace,
                case_sensitive: true,
                occurrence: Occurrence::First,
            };
            found.push((vec![action], 1.4 + extra));
        }
    }
}

/// Ways to remove all text up to, or from, some point.
fn cuts(old: &str, gone: Range<usize>, extra: f32, found: &mut Vec<Made>) {
    let all = tokens(old);
    let affix = |prefix: &str, suffix: &str| Action::RemoveAffix {
        prefix: prefix.into(),
        suffix: suffix.into(),
        case_sensitive: true,
    };
    let cut = |marker: &str, after, include_marker| Action::Cut {
        marker: marker.into(),
        after,
        include_marker,
        case_sensitive: true,
    };
    let text = |t: &Token| &old[t.range.clone()];
    let within = |t: &&Token| t.range.start >= gone.start && t.range.end <= gone.end;
    if gone.start == 0 && gone.end < old.len() {
        found.push((vec![affix(&old[gone.clone()], "")], 1.05 + extra));
        if let Some(last) = all.iter().rfind(within).filter(|t| t.kind == Kind::Mark) {
            found.push((vec![cut(text(last), false, true)], 1.3));
        }
        if let Some(next) = all
            .iter()
            .find(|t| t.range.start == gone.end && t.kind != Kind::Digits)
        {
            found.push((vec![cut(text(next), false, false)], 1.5));
        }
    }
    if gone.end == old.len() && gone.start > 0 {
        found.push((vec![affix("", &old[gone.clone()])], 1.05 + extra));
        if let Some(first) = all.iter().find(within).filter(|t| t.kind == Kind::Mark) {
            found.push((vec![cut(text(first), true, true)], 1.3));
        }
        if let Some(last) = all
            .iter()
            .find(|t| t.range.end == gone.start && t.kind != Kind::Digits)
        {
            found.push((vec![cut(text(last), true, false)], 1.5));
        }
    }
}

/// Dates, numbers and the like put into the middle of the name.
fn insertions(old: &str, new: &str, facts: &Facts<'_>) -> Vec<Made> {
    let mut found = Vec::new();
    let (was, is) = widened(old, difference(old, new));
    if was.start == 0 || was.end == old.len() || is.is_empty() {
        return found;
    }
    let count = |t: &str| t.graphemes(true).count();
    for (pieces, cost) in readings(&new[is], None, facts) {
        let blocks: Vec<Block> = pieces.into_iter().filter_map(Piece::block).collect();
        if !blocks.iter().any(is_live) {
            continue;
        }
        let position = Position::FromStart(count(&old[..was.start]));
        let mut actions = Vec::new();
        if !was.is_empty() {
            actions.push(Action::Delete {
                skip: count(&old[..was.start]),
                count: count(&old[was.clone()]),
                from_end: false,
            });
        }
        actions.push(Action::AddText {
            text: template_source(&blocks),
            position,
        });
        found.push((actions, cost + 1.5));
    }
    found
}

/// Whether a block depends on the item.
fn is_live(block: &Block) -> bool {
    !matches!(block, Block::Text(_))
}

/// Where a part of the new name comes from.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Block(Block),
    /// These tokens of the old name.
    Old(Range<usize>),
    /// This number of the old name, filled up to so many digits.
    Padded(usize, usize),
}

impl Piece {
    fn block(self) -> Option<Block> {
        match self {
            Piece::Block(block) => Some(block),
            _ => None,
        }
    }
}

/// The likeliest ways to read a new name as a sequence of pieces.
fn readings(new: &str, old: Option<(&str, &[Token])>, facts: &Facts<'_>) -> Vec<(Vec<Piece>, f32)> {
    let own = tokens(new);
    // Readings of the text before each token.
    let mut table: Vec<Vec<(Vec<Piece>, f32)>> = vec![Vec::new(); own.len() + 1];
    table[0].push((Vec::new(), 0.0));
    for at in 0..own.len() {
        let mut sofar = std::mem::take(&mut table[at]);
        sofar.sort_by(|(_, a), (_, b)| a.total_cmp(b));
        sofar.truncate(READINGS);
        for (piece, end, cost) in options(new, &own, at, old, facts) {
            let counts = |p: &Piece| matches!(p, Piece::Block(Block::Counter(_)));
            for (before, sum) in &sofar {
                if counts(&piece) && before.iter().any(counts) {
                    continue;
                }
                let mut all = before.clone();
                push(&mut all, piece.clone());
                table[end].push((all, sum + cost));
            }
        }
    }
    let mut all = table.pop().unwrap_or_default();
    all.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    all.truncate(READINGS);
    all
}

/// Adds a piece, joining it to the last one where they are one text.
fn push(pieces: &mut Vec<Piece>, piece: Piece) {
    match (pieces.last_mut(), piece) {
        (Some(Piece::Block(Block::Text(last))), Piece::Block(Block::Text(next))) => {
            last.push_str(&next);
        }
        (Some(Piece::Old(last)), Piece::Old(next)) if last.end == next.start => {
            last.end = next.end;
        }
        (_, piece) => pieces.push(piece),
    }
}

/// What the new name may say from token `at` on: the piece, the token after it
/// and how far-fetched that is.
fn options(
    new: &str,
    own: &[Token],
    at: usize,
    old: Option<(&str, &[Token])>,
    facts: &Facts<'_>,
) -> Vec<(Piece, usize, f32)> {
    let token = &own[at];
    let rest = &new[token.range.start..];
    let text = &new[token.range.clone()];
    // The token that starts right behind so many bytes.
    let end_after = |length: usize| {
        let end = token.range.start + length;
        if end == new.len() {
            return Some(own.len());
        }
        own.iter().position(|t| t.range.start == end)
    };
    // A word the old name has as well was hardly typed for its own sake.
    let known =
        old.is_some_and(|(old, tokens)| tokens.iter().any(|t| old[t.range.clone()] == *text));
    let fixed = match token.kind {
        Kind::Mark => 0.15,
        Kind::Digits if is_year(text) => 0.9,
        Kind::Digits => 2.0,
        Kind::Latin | Kind::Other if known => 1.8,
        Kind::Latin | Kind::Other => 1.0,
    };
    let mut found = vec![(Piece::Block(Block::Text(text.into())), at + 1, fixed)];
    for (value, block, cost) in &facts.values {
        if rest.starts_with(value.as_str())
            && let Some(end) = end_after(value.len())
        {
            found.push((Piece::Block(block.clone()), end, *cost));
        }
    }
    if token.kind == Kind::Digits {
        for (counter, cost) in facts.counters(text) {
            found.push((Piece::Block(Block::Counter(counter)), at + 1, cost));
        }
    }
    let Some((old, tokens)) = old else {
        return found;
    };
    for first in 0..tokens.len() {
        let start = tokens[first].range.start;
        let mut longest = None;
        for last in first..tokens.len() {
            let run = &old[start..tokens[last].range.end];
            if !rest.starts_with(run) {
                break;
            }
            if let Some(end) = end_after(run.len()) {
                longest = Some((last + 1, end));
            }
        }
        if let Some((last, end)) = longest
            && tokens[first..last].iter().any(|t| t.kind != Kind::Mark)
        {
            let whole = first == 0 && last == tokens.len();
            let cost = if whole { 0.4 } else { 0.7 };
            found.push((Piece::Old(first..last), end, cost));
        }
        let number = &old[tokens[first].range.clone()];
        if token.kind == Kind::Digits
            && tokens[first].kind == Kind::Digits
            && number.len() < text.len()
            && text.trim_start_matches('0') == number
        {
            found.push((Piece::Padded(first, text.len()), at + 1, 0.8));
        }
    }
    found
}

/// Rules that put these pieces together.
fn build(old: &str, tokens: &[Token], pieces: &[Piece], facts: &Facts<'_>) -> Vec<Made> {
    let from_old = |p: &Piece| !matches!(p, Piece::Block(_));
    let blocks = |pieces: &[Piece]| -> Vec<Block> {
        pieces.iter().cloned().filter_map(Piece::block).collect()
    };
    let Some(first) = pieces.iter().position(from_old) else {
        let blocks = blocks(pieces);
        // The same name for everything is hardly what anyone wants.
        let cost = if blocks.iter().any(is_live) { 0.2 } else { 3.2 };
        return vec![(vec![Action::template(template_source(&blocks))], cost)];
    };
    let last = pieces.iter().rposition(from_old).unwrap_or(first);
    let (before, behind) = (blocks(&pieces[..first]), blocks(&pieces[last + 1..]));
    if first == last {
        let (range, width) = match &pieces[first] {
            Piece::Old(range) => (range.clone(), None),
            Piece::Padded(token, width) => (*token..*token + 1, Some(*width)),
            Piece::Block(_) => return Vec::new(),
        };
        let kept = &old[tokens[range.start].range.start..tokens[range.end - 1].range.end];
        let mut ways: Vec<Made> = if kept == old {
            vec![(Vec::new(), 0.0)]
        } else {
            extractions(old, kept, facts)
        };
        for (actions, _) in &mut ways {
            if let Some(width) = width {
                actions.push(Action::PadNumbers {
                    width,
                    occurrence: Occurrence::All,
                });
            }
            actions.extend(surround(&before, &behind));
        }
        ways.retain(|(actions, _)| !actions.is_empty());
        return ways;
    }
    let live_ends = before.iter().chain(&behind).any(is_live);
    let (middle, ends) = if live_ends {
        (&pieces[first..=last], surround(&before, &behind))
    } else {
        (pieces, Vec::new())
    };
    patterns(old, tokens, middle)
        .into_iter()
        .map(|(action, cost)| {
            let mut actions = vec![action];
            actions.extend(ends.iter().cloned());
            (actions, cost)
        })
        .collect()
}

/// Ways to leave only `kept` of the old name.
fn extractions(old: &str, kept: &str, facts: &Facts<'_>) -> Vec<Made> {
    let mut found = edits(old, kept);
    for (actions, cost, _) in library() {
        if after(&actions, old, &facts.input).as_deref() == Some(kept) {
            found.push((actions, cost));
        }
    }
    found.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    found.truncate(8);
    found
}

/// Puts something in front of the name and behind it.
fn surround(before: &[Block], behind: &[Block]) -> Vec<Action> {
    let number = |counter: &Counter, separator: &str, position| Action::Number {
        start: counter.start,
        step: counter.step,
        padding: counter.width,
        separator: separator.to_string(),
        position,
        per_folder: counter.per_folder,
        numbering: Numbering::default(),
    };
    match (before, behind) {
        ([], []) => return Vec::new(),
        ([], [Block::Counter(c)]) => return vec![number(c, "", Position::End)],
        ([], [Block::Text(s), Block::Counter(c)]) => return vec![number(c, s, Position::End)],
        ([Block::Counter(c)], []) => return vec![number(c, "", Position::Start)],
        ([Block::Counter(c), Block::Text(s)], []) => return vec![number(c, s, Position::Start)],
        _ => {}
    }
    let live = |blocks: &[Block]| blocks.iter().any(is_live);
    if !before.is_empty() && !behind.is_empty() && (live(before) || live(behind)) {
        let mut all = before.to_vec();
        all.push(Block::Name);
        all.extend_from_slice(behind);
        return vec![Action::template(template_source(&all))];
    }
    [(before, Position::Start), (behind, Position::End)]
        .into_iter()
        .filter(|(blocks, _)| !blocks.is_empty())
        .map(|(blocks, position)| Action::AddText {
            text: template_source(blocks),
            position,
        })
        .collect()
}

/// Regular expressions that pick several parts of the old name and put them
/// together anew.
fn patterns(old: &str, tokens: &[Token], pieces: &[Piece]) -> Vec<(Action, f32)> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Old(range) if !groups.contains(range) => groups.push(range.clone()),
            Piece::Old(_) | Piece::Block(Block::Text(_)) => {}
            // Neither a date nor a number can be written by an expression.
            _ => return Vec::new(),
        }
    }
    groups.sort_by_key(|g| g.start);
    if groups.windows(2).any(|w| w[0].end > w[1].start) {
        return Vec::new();
    }
    let mut replacement = String::new();
    for (at, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Block(Block::Text(text)) => replacement.push_str(&text.replace('$', "$$")),
            Piece::Old(range) => {
                let number = groups.iter().position(|g| g == range).unwrap_or(0) + 1;
                let digit_next = matches!(pieces.get(at + 1),
                    Some(Piece::Block(Block::Text(t))) if t.starts_with(|c: char| c.is_ascii_digit()));
                replacement.push_str(&if digit_next {
                    format!("${{{number}}}")
                } else {
                    format!("${number}")
                });
            }
            _ => {}
        }
    }
    let gap = |range: Range<usize>, loose: bool| -> String {
        let mut out = String::new();
        for token in &tokens[range] {
            let text = &old[token.range.clone()];
            match token.kind {
                Kind::Digits => out.push_str(r"\d+"),
                Kind::Latin | Kind::Other if loose => out.push_str(".+?"),
                _ => out.push_str(&regex::escape(text)),
            }
        }
        out
    };
    let mut found = Vec::new();
    for (loose, cost) in [(true, 0.9), (false, 1.0)] {
        let mut pattern = String::from("^");
        let mut at = 0;
        for (number, group) in groups.iter().enumerate() {
            pattern.push_str(&gap(at..group.start, loose));
            let kinds = |kind| tokens[group.clone()].iter().all(|t| t.kind == kind);
            let digits = tokens[group.clone()].iter().any(|t| t.kind == Kind::Digits);
            // Two groups without anything between them.
            let touches = groups.get(number + 1).is_some_and(|n| n.start == group.end)
                || (number > 0 && groups[number - 1].end == group.start);
            pattern.push_str(if kinds(Kind::Digits) {
                r"(\d+)"
            } else if touches && !digits {
                r"(\D+)"
            } else if group.end == tokens.len() {
                "(.+)"
            } else {
                "(.+?)"
            });
            at = group.end;
        }
        pattern.push_str(&gap(at..tokens.len(), loose));
        pattern.push('$');
        let action = Action::Regex {
            pattern,
            replacement: replacement.clone(),
            case_sensitive: false,
            first_only: true,
        };
        if found.iter().all(|(a, _)| *a != action) {
            found.push((action, cost));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use jiff::civil::DateTime;

    use super::*;
    use crate::meta::{ExifData, Metadata};

    /// What the best guess, and all guesses, make of other names. Examples are
    /// the first names of the list.
    fn learn(examples: &[(&str, &str)], others: &[&str], meta: &Metadata) -> Vec<Vec<String>> {
        let input = |name| NameInput {
            name,
            is_dir: false,
            parents: &[],
            folder: 0,
            meta,
        };
        let given: Vec<Example<'_>> = examples
            .iter()
            .enumerate()
            .map(|(index, (old, new))| Example {
                input: input(old),
                index,
                folder_index: index,
                new,
            })
            .collect();
        infer(&given)
            .iter()
            .map(|rules| {
                let pipeline = Pipeline::compile(rules).unwrap();
                others
                    .iter()
                    .zip(examples.len()..)
                    .map(|(name, index)| pipeline.apply(&input(name), index).unwrap())
                    .collect()
            })
            .collect()
    }

    fn best(examples: &[(&str, &str)], others: &[&str]) -> Vec<String> {
        learn(examples, others, &Metadata::default())
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    #[test]
    fn a_new_name_with_a_number() {
        assert_eq!(
            best(
                &[("IMG_3821.jpg", "台南旅遊_001.jpg")],
                &["IMG_3822.jpg", "DSC_7.png"]
            ),
            ["台南旅遊_002.jpg", "台南旅遊_003.png"]
        );
        // The second example shows the step.
        assert_eq!(
            best(&[("a.x", "甲010.x"), ("b.x", "甲020.x")], &["c.x"]),
            ["甲030.x"]
        );
        assert_eq!(
            best(&[("IMG_3821.jpg", "001_IMG_3821.jpg")], &["b.jpg"]),
            ["002_b.jpg"]
        );
    }

    #[test]
    fn text_that_goes_or_changes() {
        let others = ["IMG_9.jpg", "DSC_12.jpg"];
        let found = learn(
            &[("IMG_3821.jpg", "3821.jpg")],
            &others,
            &Metadata::default(),
        );
        assert_eq!(found[0], ["9.jpg", "DSC_12.jpg"]);
        // Cutting at the separator is another sensible reading.
        assert!(found.iter().any(|f| f[..] == ["9.jpg", "12.jpg"]));
        assert_eq!(
            best(&[("會議-初稿.docx", "會議-定稿.docx")], &["報告-初稿.docx"]),
            ["報告-定稿.docx"]
        );
        // A second example rules out the wrong guesses.
        let both = [("IMG_3821.jpg", "3821.jpg"), ("DSC_12.jpg", "12.jpg")];
        assert_eq!(best(&both, &["ABCD_5.jpg"]), ["5.jpg"]);
    }

    #[test]
    fn ready_made_changes() {
        for (old, new, other, expected) in [
            ("Hello World.TXT", "hello world.txt", "ABC.TXT", "abc.txt"),
            ("第1話.mkv", "第01話.mkv", "第2話.mkv", "第02話.mkv"),
            ("a - 複製.txt", "a.txt", "b (2).txt", "b.txt"),
            ("a b c.txt", "a_b_c.txt", "d e.txt", "d_e.txt"),
            ("[組] 甲.mp4", "甲.mp4", "[x] 乙.mp4", "乙.mp4"),
            ("会议.txt", "會議.txt", "记录.txt", "記錄.txt"),
        ] {
            assert_eq!(best(&[(old, new)], &[other]), [expected], "{old} -> {new}");
        }
    }

    #[test]
    fn parts_picked_and_put_together_anew() {
        assert_eq!(
            best(
                &[("甲團 - 晨歌.mp3", "晨歌 - 甲團.mp3")],
                &["U2 - One.mp3", "none.mp3"]
            ),
            ["One - U2.mp3", "none.mp3"]
        );
        assert_eq!(
            best(
                &[("[字幕組] 台北散步 01.mp4", "台北散步 第01集.mp4")],
                &["[別組] 高雄 12.mp4"]
            ),
            ["高雄 第12集.mp4"]
        );
        assert_eq!(
            best(&[("S1E5.mkv", "1x5.mkv")], &["S2E13.mkv"]),
            ["2x13.mkv"]
        );
        // A number of the old name, filled up.
        assert_eq!(
            best(&[("EP7.mp4", "散步_07.mp4")], &["EP12.mp4"]),
            ["散步_12.mp4"]
        );
    }

    #[test]
    fn dates_and_where_they_come_from() {
        let day = |d| DateTime::new(2026, 12, d, 9, 30, 0, 0).ok();
        let meta = |taken, modified| Metadata {
            modified: day(modified),
            exif: Some(ExifData {
                taken: day(taken),
                ..ExifData::default()
            }),
            ..Metadata::default()
        };
        let first = meta(26, 26);
        let input = NameInput {
            name: "IMG_1.jpg",
            is_dir: false,
            parents: &["台南".to_string()],
            folder: 0,
            meta: &first,
        };
        let example = |new| Example {
            input,
            index: 0,
            folder_index: 0,
            new,
        };
        let second = meta(25, 27);
        let other = NameInput {
            name: "IMG_2.jpg",
            meta: &second,
            ..input
        };
        let results = |new| -> Vec<String> {
            infer(&[example(new)])
                .iter()
                .map(|rules| Pipeline::compile(rules).unwrap().apply(&other, 1).unwrap())
                .collect()
        };
        let found = results("2026-12-26 IMG_1.jpg");
        assert_eq!(found[0], "2026-12-25 IMG_2.jpg");
        // It could just as well be the date of the last change.
        assert!(found.contains(&"2026-12-27 IMG_2.jpg".to_string()));
        assert_eq!(results("20261226_台南_001.jpg")[0], "20261225_台南_002.jpg");
    }

    #[test]
    fn examples_that_contradict_each_other_give_nothing() {
        assert!(best(&[("a.txt", "x.txt"), ("b.txt", "完全不同.pdf")], &["c"]).is_empty());
        assert!(best(&[("a.txt", "a.txt")], &["b"]).is_empty());
    }

    #[test]
    fn whole_characters_only() {
        let family = "👨‍👩‍👧";
        let old = format!("a{family}b.txt");
        assert_eq!(
            best(&[(&old, "ab.txt")], &[&format!("c{family}.txt")]),
            ["c.txt"]
        );
        for text in [family, "e\u{301}x", "中1文"] {
            let all: String = tokens(text)
                .iter()
                .map(|t| &text[t.range.clone()])
                .collect();
            assert_eq!(all, text);
        }
    }
}
