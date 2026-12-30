//! Compiles a rule list once and applies it to many names.

use std::cmp::Ordering;

use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::case::convert_case;
use crate::chinese::convert_chinese;
use crate::meta::{MetaNeeds, Metadata};
use crate::numbering::{Existing, NumberOrder, Numbering, Place, Series, places, settle};
use crate::rules::{Action, ExtensionMode, NormalForm, Occurrence, Position, Rule, Target};
use crate::template::{Context, Counter, Template, TemplateError, counter_value, pad_number};
use crate::tidy::{self, BracketKind};
use crate::width::{to_full_width, to_half_width};

/// Everything known about one item when its new name is computed.
#[derive(Debug, Clone, Copy)]
pub struct NameInput<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    /// Names of the folders above it, nearest first.
    pub parents: &'a [String],
    /// Which folder of the batch it is in.
    pub folder: usize,
    pub meta: &'a Metadata,
}

/// All items to be renamed together, in the order of the list.
pub struct Batch<'a> {
    pub items: &'a [NameInput<'a>],
    /// For each folder, the names in it that are not part of the batch. Needed
    /// only if the pipeline `needs_neighbours`.
    pub others: &'a [Vec<String>],
    /// The order of names, with 2 before 10.
    pub compare: &'a dyn Fn(&str, &str) -> Ordering,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompileError {
    Pattern { rule: usize, message: String },
    Template { rule: usize, error: TemplateError },
}

impl CompileError {
    /// Index of the offending rule in the list given to `compile`.
    pub fn rule(&self) -> usize {
        match self {
            CompileError::Pattern { rule, .. } | CompileError::Template { rule, .. } => *rule,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// The item lacks the value a template token asks for.
    MissingValue(&'static str),
    /// A rule produced an implausibly long name.
    TooLong,
}

enum Step {
    Literal {
        regex: Regex,
        replace: String,
        occurrence: Occurrence,
    },
    Pattern {
        regex: Regex,
        replacement: String,
        first_only: bool,
    },
    AddText {
        text: Template,
        position: Position,
    },
    Template(Template),
    Affix {
        prefix: Option<Regex>,
        suffix: Option<Regex>,
    },
    Cut {
        marker: Regex,
        after: bool,
        include_marker: bool,
    },
    Other(Action),
}

/// A step that counts.
struct Counting {
    step: usize,
    numbering: Numbering,
    /// Present if numbers in use matter.
    series: Option<Series>,
}

pub struct Pipeline {
    steps: Vec<(Target, Step)>,
    counting: Vec<Counting>,
    needs: MetaNeeds,
}

/// Upper bound that stops chained rules from growing a name without limit.
const MAX_NAME_BYTES: usize = 4096;

/// Splits a name into stem and extension (without the dot). Folders and names
/// such as `.gitignore` have no extension.
pub fn split_name(name: &str, is_dir: bool) -> (&str, Option<&str>) {
    if is_dir {
        return (name, None);
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => (&name[..dot], Some(&name[dot + 1..])),
        _ => (name, None),
    }
}

pub fn join_name(stem: &str, extension: Option<&str>) -> String {
    match extension {
        Some(extension) if !extension.is_empty() => format!("{stem}.{extension}"),
        _ => stem.to_string(),
    }
}

impl Pipeline {
    pub fn compile(rules: &[Rule]) -> Result<Self, CompileError> {
        let mut steps = Vec::new();
        let mut counting = Vec::new();
        let mut needs = MetaNeeds::default();
        for (index, rule) in rules.iter().enumerate() {
            if !rule.enabled {
                continue;
            }
            let pattern_error = |e: regex::Error| CompileError::Pattern {
                rule: index,
                message: e.to_string(),
            };
            let template = |source: &str| {
                Template::parse(source)
                    .map_err(|error| CompileError::Template { rule: index, error })
            };
            let step = match &rule.action {
                Action::Replace {
                    find,
                    replace,
                    case_sensitive,
                    occurrence,
                } => {
                    if find.is_empty() {
                        continue;
                    }
                    Step::Literal {
                        regex: build_regex(&regex::escape(find), *case_sensitive)
                            .map_err(pattern_error)?,
                        replace: replace.clone(),
                        occurrence: *occurrence,
                    }
                }
                Action::RemoveText {
                    text,
                    case_sensitive,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    Step::Literal {
                        regex: build_regex(&regex::escape(text), *case_sensitive)
                            .map_err(pattern_error)?,
                        replace: String::new(),
                        occurrence: Occurrence::All,
                    }
                }
                Action::Wildcard {
                    pattern,
                    replacement,
                    case_sensitive,
                } => {
                    if pattern.is_empty() {
                        continue;
                    }
                    Step::Pattern {
                        regex: build_regex(&wildcard_to_regex(pattern), *case_sensitive)
                            .map_err(pattern_error)?,
                        replacement: brace_group_references(replacement),
                        first_only: true,
                    }
                }
                Action::Regex {
                    pattern,
                    replacement,
                    case_sensitive,
                    first_only,
                } => {
                    if pattern.is_empty() {
                        continue;
                    }
                    Step::Pattern {
                        regex: build_regex(pattern, *case_sensitive).map_err(pattern_error)?,
                        replacement: brace_group_references(replacement),
                        first_only: *first_only,
                    }
                }
                Action::AddText { text, position } => {
                    let text = template(text)?;
                    text.needs(&mut needs);
                    if text.has_counter() {
                        counting.push(Counting {
                            step: steps.len(),
                            numbering: Numbering::default(),
                            series: None,
                        });
                    }
                    Step::AddText {
                        text,
                        position: *position,
                    }
                }
                Action::Template {
                    template: source,
                    numbering,
                } => {
                    if source.is_empty() {
                        continue;
                    }
                    let parsed = template(source)?;
                    parsed.needs(&mut needs);
                    if parsed.has_counter() {
                        let series = parsed.series().map(|(pattern, counter)| Series {
                            pattern: series_pattern(&pattern),
                            counter,
                        });
                        counting.push(Counting {
                            step: steps.len(),
                            numbering: *numbering,
                            series,
                        });
                    }
                    Step::Template(parsed)
                }
                Action::Number {
                    start,
                    step,
                    padding,
                    separator,
                    position,
                    per_folder,
                    numbering,
                } => {
                    let separator = regex::escape(separator);
                    let pattern = match position {
                        Position::Start | Position::FromStart(0) => {
                            Some(format!(r"^(\d+){separator}.*$"))
                        }
                        Position::End | Position::FromEnd(0) => {
                            Some(format!(r"^.*?{separator}(\d+)$"))
                        }
                        // In the middle of a name it could be any number.
                        Position::FromStart(_) | Position::FromEnd(_) => None,
                    };
                    counting.push(Counting {
                        step: steps.len(),
                        numbering: *numbering,
                        series: pattern.map(|pattern| Series {
                            pattern: series_pattern(&pattern),
                            counter: Counter {
                                per_folder: *per_folder,
                                width: *padding,
                                start: *start,
                                step: *step,
                                ..Counter::default()
                            },
                        }),
                    });
                    Step::Other(rule.action.clone())
                }
                Action::RemoveAffix {
                    prefix,
                    suffix,
                    case_sensitive,
                } => {
                    let anchored = |text: &str, pattern: String| {
                        (!text.is_empty())
                            .then(|| build_regex(&pattern, *case_sensitive))
                            .transpose()
                            .map_err(pattern_error)
                    };
                    Step::Affix {
                        prefix: anchored(prefix, format!("^{}", regex::escape(prefix)))?,
                        suffix: anchored(suffix, format!("{}$", regex::escape(suffix)))?,
                    }
                }
                Action::Cut {
                    marker,
                    after,
                    include_marker,
                    case_sensitive,
                } => {
                    if marker.is_empty() {
                        continue;
                    }
                    Step::Cut {
                        marker: build_regex(&regex::escape(marker), *case_sensitive)
                            .map_err(pattern_error)?,
                        after: *after,
                        include_marker: *include_marker,
                    }
                }
                other => Step::Other(other.clone()),
            };
            steps.push((rule.target, step));
        }
        for count in &mut counting {
            if count.numbering.order == NumberOrder::Taken {
                needs.exif = true;
            }
            if count.numbering.existing == Existing::Ignore {
                count.series = None;
            }
        }
        Ok(Pipeline {
            steps,
            counting,
            needs,
        })
    }

    /// Whether names that stay as they are influence the new ones.
    pub fn needs_neighbours(&self) -> bool {
        self.counting.iter().any(|c| c.series.is_some())
    }

    pub fn needs(&self) -> MetaNeeds {
        self.needs
    }

    /// The new name of one item, whose turn is `index` in every numbering.
    pub fn apply(&self, input: &NameInput<'_>, index: usize) -> Result<String, ApplyError> {
        self.apply_at(input, index, index)
    }

    /// The new name of one item by its place among all items and among those of
    /// its folder.
    pub fn apply_at(
        &self,
        input: &NameInput<'_>,
        all: usize,
        folder: usize,
    ) -> Result<String, ApplyError> {
        self.run(input, &|_| Place { all, folder })
    }

    /// The new names of a batch.
    pub fn apply_all(&self, batch: &Batch<'_>) -> Vec<Result<String, ApplyError>> {
        let mut table: Vec<Vec<Place>> = self
            .counting
            .iter()
            .map(|c| places(batch, c.numbering))
            .collect();
        for (row, count) in self.counting.iter().enumerate() {
            let Some(series) = &count.series else {
                continue;
            };
            let mut places = std::mem::take(&mut table[row]);
            let keeps = |item: usize, turn: usize| {
                let input = &batch.items[item];
                let place = |step: usize| {
                    if step == count.step {
                        return Place {
                            all: turn,
                            folder: turn,
                        };
                    }
                    self.place(&table, step, item)
                };
                let stem = |name: &str| split_name(name, input.is_dir).0.to_string();
                self.run(input, &place)
                    .is_ok_and(|name| stem(&name) == stem(input.name))
            };
            settle(batch, count.numbering.existing, series, &mut places, &keeps);
            table[row] = places;
        }
        batch
            .items
            .iter()
            .enumerate()
            .map(|(item, input)| self.run(input, &|step| self.place(&table, step, item)))
            .collect()
    }

    fn place(&self, table: &[Vec<Place>], step: usize, item: usize) -> Place {
        self.counting
            .iter()
            .position(|c| c.step == step)
            .and_then(|row| table[row].get(item))
            .copied()
            .unwrap_or_default()
    }

    fn run(
        &self,
        input: &NameInput<'_>,
        place: &dyn Fn(usize) -> Place,
    ) -> Result<String, ApplyError> {
        let (original_stem, original_extension) = split_name(input.name, input.is_dir);
        let mut stem = original_stem.to_string();
        let mut extension = original_extension.map(str::to_string);

        for (at, (target, step)) in self.steps.iter().enumerate() {
            if let Step::Other(Action::Extension { mode, value }) = step {
                if !input.is_dir {
                    apply_extension(&mut extension, *mode, value);
                }
                continue;
            }
            let Place { all, folder } = place(at);
            let run = |part: &str, stem: &str, extension: &str| {
                let context = Context {
                    name: stem,
                    original: original_stem,
                    extension,
                    parents: input.parents,
                    index: all,
                    folder_index: folder,
                    meta: input.meta,
                };
                transform(step, part, &context)
            };
            let current_extension = extension.clone().unwrap_or_default();
            match target {
                Target::Stem => stem = run(&stem, &stem, &current_extension)?,
                Target::Extension => {
                    if extension.is_some() {
                        let changed = run(&current_extension, &stem, &current_extension)?;
                        extension = (!changed.is_empty()).then_some(changed);
                    }
                }
                Target::Full => {
                    let full = join_name(&stem, extension.as_deref());
                    let changed = run(&full, &stem, &current_extension)?;
                    let (new_stem, new_extension) = split_name(&changed, input.is_dir);
                    stem = new_stem.to_string();
                    extension = new_extension.map(str::to_string);
                }
            }
            if stem.len() + extension.as_ref().map_or(0, String::len) > MAX_NAME_BYTES {
                return Err(ApplyError::TooLong);
            }
        }
        Ok(join_name(&stem, extension.as_deref()))
    }
}

fn apply_extension(extension: &mut Option<String>, mode: ExtensionMode, value: &str) {
    let value = value.trim_start_matches('.');
    match mode {
        ExtensionMode::Lower => *extension = extension.take().map(|e| e.to_lowercase()),
        ExtensionMode::Upper => *extension = extension.take().map(|e| e.to_uppercase()),
        ExtensionMode::Unify => {
            *extension = extension.take().map(|e| tidy::unify_extension(&e));
        }
        ExtensionMode::Replace => {
            if !value.is_empty() {
                *extension = Some(value.to_string());
            }
        }
        ExtensionMode::Append => {
            if !value.is_empty() {
                *extension = Some(match extension.take() {
                    Some(old) => format!("{old}.{value}"),
                    None => value.to_string(),
                });
            }
        }
        ExtensionMode::Remove => *extension = None,
    }
}

fn transform(step: &Step, part: &str, context: &Context<'_>) -> Result<String, ApplyError> {
    let render = |t: &Template| t.render(context).map_err(ApplyError::MissingValue);
    Ok(match step {
        Step::Literal {
            regex,
            replace,
            occurrence,
        } => {
            let replacement = regex::NoExpand(replace);
            match occurrence {
                Occurrence::All => regex.replace_all(part, replacement).into_owned(),
                Occurrence::First => regex.replace(part, replacement).into_owned(),
                Occurrence::Last => match regex.find_iter(part).last() {
                    Some(found) => {
                        format!(
                            "{}{replace}{}",
                            &part[..found.start()],
                            &part[found.end()..]
                        )
                    }
                    None => part.to_string(),
                },
            }
        }
        Step::Pattern {
            regex,
            replacement,
            first_only,
        } => {
            let limit = if *first_only { 1 } else { 0 };
            regex
                .replacen(part, limit, replacement.as_str())
                .into_owned()
        }
        Step::AddText { text, position } => insert_at(part, &render(text)?, *position),
        Step::Template(template) => render(template)?,
        Step::Affix { prefix, suffix } => {
            let mut rest = part;
            if let Some(found) = prefix.as_ref().and_then(|r| r.find(rest)) {
                rest = &rest[found.end()..];
            }
            if let Some(found) = suffix.as_ref().and_then(|r| r.find(rest)) {
                rest = &rest[..found.start()];
            }
            // A name that is nothing but the affix keeps it.
            if rest.is_empty() { part } else { rest }.to_string()
        }
        Step::Cut {
            marker,
            after,
            include_marker,
        } => match marker.find(part) {
            None => part.to_string(),
            Some(found) => match (after, include_marker) {
                (false, false) => part[found.start()..].to_string(),
                (false, true) => part[found.end()..].to_string(),
                (true, false) => part[..found.end()].to_string(),
                (true, true) => part[..found.start()].to_string(),
            },
        },
        Step::Other(action) => match action {
            Action::Delete {
                skip,
                count,
                from_end,
            } => slice_graphemes(part, *skip, *count, *from_end, false),
            Action::Keep {
                skip,
                count,
                from_end,
            } => slice_graphemes(part, *skip, *count, *from_end, true),
            Action::Number {
                start,
                step,
                padding,
                separator,
                position,
                per_folder,
                ..
            } => {
                let index = if *per_folder {
                    context.folder_index
                } else {
                    context.index
                };
                let value =
                    counter_value(*start, *step, index).ok_or(ApplyError::MissingValue("n"))?;
                let number = pad_number(value, *padding);
                let text = match position {
                    Position::Start => format!("{number}{separator}"),
                    Position::End => format!("{separator}{number}"),
                    Position::FromStart(0) => format!("{number}{separator}"),
                    Position::FromEnd(0) => format!("{separator}{number}"),
                    Position::FromStart(_) | Position::FromEnd(_) => number,
                };
                insert_at(part, &text, *position)
            }
            Action::Case { mode } => convert_case(part, *mode),
            Action::Width { to_full, options } => {
                if *to_full {
                    to_full_width(part, *options)
                } else {
                    to_half_width(part, *options)
                }
            }
            Action::Cleanup {
                trim,
                collapse_spaces,
                remove_copy_suffix,
                remove_shortcut_suffix,
                remove_urls,
                collapse_separators,
            } => {
                let mut text = part.to_string();
                if *remove_urls {
                    text = tidy::remove_urls(&text);
                }
                if *remove_shortcut_suffix {
                    text = tidy::remove_shortcut_marks(&text);
                }
                if *remove_copy_suffix {
                    text = tidy::remove_copy_marks(&text);
                }
                if *collapse_separators {
                    text = tidy::collapse_separators(&text);
                }
                if *collapse_spaces {
                    text = tidy::collapse_spaces(&text);
                }
                if *trim {
                    text = text.trim().to_string();
                }
                text
            }
            Action::Brackets {
                round,
                square,
                curly,
                corner,
                keep_content,
            } => {
                let wanted = |kind| match kind {
                    BracketKind::Round => *round,
                    BracketKind::Square => *square,
                    BracketKind::Curly => *curly,
                    BracketKind::Corner => *corner,
                };
                tidy::remove_brackets(part, &wanted, *keep_content)
            }
            Action::TrimDigits {
                start,
                end,
                separators,
            } => tidy::trim_digits(part, *start, *end, *separators),
            Action::Separators {
                space,
                underscore,
                hyphen,
                dot,
                to,
            } => {
                let chosen = |c| match c {
                    ' ' | '\u{3000}' => *space,
                    '_' | '＿' => *underscore,
                    '-' | '－' | '–' | '—' => *hyphen,
                    '.' | '．' => *dot,
                    _ => false,
                };
                tidy::unify_separators(part, chosen, to)
            }
            Action::PadNumbers { width, occurrence } => {
                tidy::pad_numbers(part, *width, *occurrence)
            }
            Action::Normalize { form } => match form {
                NormalForm::Nfc => part.nfc().collect(),
                NormalForm::Nfkc => part.nfkc().collect(),
            },
            Action::Chinese { to } => convert_chinese(part, *to),
            _ => part.to_string(),
        },
    })
}

fn insert_at(text: &str, inserted: &str, position: Position) -> String {
    let boundaries: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    let last = boundaries.len() - 1;
    let index = match position {
        Position::Start => 0,
        Position::End => last,
        Position::FromStart(n) => n.min(last),
        Position::FromEnd(n) => last - n.min(last),
    };
    let at = boundaries[index];
    format!("{}{inserted}{}", &text[..at], &text[at..])
}

fn slice_graphemes(text: &str, skip: usize, count: usize, from_end: bool, keep: bool) -> String {
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let length = graphemes.len();
    let (from, to) = if from_end {
        let to = length - skip.min(length);
        (to - count.min(to), to)
    } else {
        let from = skip.min(length);
        (from, from + count.min(length - from))
    };
    if keep {
        graphemes[from..to].concat()
    } else {
        graphemes[..from]
            .iter()
            .chain(&graphemes[to..])
            .copied()
            .collect()
    }
}

fn build_regex(pattern: &str, case_sensitive: bool) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .size_limit(2 << 20)
        .build()
}

/// Built from escaped text and a few fixed pieces, so it always compiles; if a
/// very long text ever broke the size limit, no name would match.
fn series_pattern(pattern: &str) -> Regex {
    let nothing = || Regex::new("$^x").expect("a fixed pattern");
    build_regex(pattern, false).unwrap_or_else(|_| nothing())
}

/// Anchored regex for a `*`/`?` pattern. Every wildcard is a capture group.
fn wildcard_to_regex(pattern: &str) -> String {
    let mut out = String::from("^");
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // The last `*` takes what is left; earlier ones take as little as they can.
            '*' if chars.clone().any(|c| c == '*') => out.push_str("(.*?)"),
            '*' => out.push_str("(.*)"),
            '?' => out.push_str("(.)"),
            c => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    out.push('$');
    out
}

/// Turns `$1abc` into `${1}abc`; the regex crate would read it as group `1abc`.
fn brace_group_references(replacement: &str) -> String {
    let mut out = String::with_capacity(replacement.len());
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c != '$' {
            continue;
        }
        if chars.peek() == Some(&'$') {
            out.push('$');
            chars.next();
            continue;
        }
        let mut digits = String::new();
        while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
            digits.push(*d);
            chars.next();
        }
        if !digits.is_empty() {
            out.push('{');
            out.push_str(&digits);
            out.push('}');
        }
    }
    out
}

#[cfg(test)]
mod tests;
