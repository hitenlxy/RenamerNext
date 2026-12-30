//! `{token}` templates and the blocks they are made of.

use jiff::civil::DateTime;
use jiff::fmt::strtime;

use crate::meta::{MetaNeeds, Metadata};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    Unclosed,
    UnknownToken(String),
    BadArgument(String),
    /// A blank the user still has to fill in, by its label.
    Unfilled(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateSource {
    Modified,
    Created,
    /// The date a photo was taken; there is no value without one.
    ExifTaken,
    /// The date a photo was taken or, without one, the date of the last change.
    Taken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExifField {
    Make,
    Model,
    Width,
    Height,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id3Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageField {
    Width,
    Height,
    /// `1920x1080`
    Size,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CounterStyle {
    #[default]
    Digits,
    /// a, b, … z, aa, ab, …
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counter {
    pub style: CounterStyle,
    pub per_folder: bool,
    /// Digits to fill up to with zeros. Letters are never filled up.
    pub width: usize,
    pub start: i64,
    pub step: i64,
}

impl Default for Counter {
    fn default() -> Self {
        Counter {
            style: CounterStyle::Digits,
            per_folder: false,
            width: 1,
            start: 1,
            step: 1,
        }
    }
}

/// One piece of a template: fixed text, or a value that depends on the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text(String),
    /// The name as the rules before this one left it.
    Name,
    Original,
    Extension,
    /// The folder the item is in (1), the one above that (2) and so on.
    Parent(usize),
    Size,
    Counter(Counter),
    /// A date and its strftime format.
    Date(DateSource, String),
    Exif(ExifField),
    Id3(Id3Field),
    /// The track number and its digits.
    Track(usize),
    Image(ImageField),
    /// Text that a recipe asks the user for.
    Blank {
        label: String,
        value: String,
    },
}

/// Values available while expanding a template.
pub(crate) struct Context<'a> {
    pub name: &'a str,
    pub original: &'a str,
    pub extension: &'a str,
    /// Names of the folders above the item, nearest first.
    pub parents: &'a [String],
    pub index: usize,
    pub folder_index: usize,
    pub meta: &'a Metadata,
}

#[derive(Debug, Clone)]
pub(crate) struct Template {
    pub(crate) blocks: Vec<Block>,
}

pub const DEFAULT_DATE_FORMAT: &str = "%Y%m%d";
const MAX_PADDING: usize = 32;
const MAX_LEVELS: usize = 16;

/// Takes a template apart. Blanks may still be empty.
pub fn parse_template(source: &str) -> Result<Vec<Block>, TemplateError> {
    let mut blocks = Vec::new();
    let mut text = String::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                text.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                text.push('}');
            }
            '{' => {
                let mut body = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => body.push(c),
                        None => return Err(TemplateError::Unclosed),
                    }
                }
                if !text.is_empty() {
                    blocks.push(Block::Text(std::mem::take(&mut text)));
                }
                blocks.push(parse_token(&body)?);
            }
            c => text.push(c),
        }
    }
    if !text.is_empty() {
        blocks.push(Block::Text(text));
    }
    Ok(blocks)
}

/// Puts blocks together again as template text.
pub fn template_source(blocks: &[Block]) -> String {
    blocks.iter().map(Block::source).collect()
}

/// Keeps text typed by the user from ending the token it is stored in.
fn token_text(text: &str) -> String {
    text.chars().filter(|c| !"{}=".contains(*c)).collect()
}

impl Block {
    /// How the block is written in a template.
    pub fn source(&self) -> String {
        let with = |name: &str, argument: &str, usual: bool| {
            if usual {
                format!("{{{name}}}")
            } else {
                format!("{{{name}:{argument}}}")
            }
        };
        match self {
            Block::Text(text) => text.replace('{', "{{").replace('}', "}}"),
            Block::Name => "{name}".into(),
            Block::Original => "{orig}".into(),
            Block::Extension => "{ext}".into(),
            Block::Parent(level) => with("parent", &level.to_string(), *level == 1),
            Block::Size => "{size}".into(),
            Block::Counter(c) => {
                let name = match (c.style, c.per_folder) {
                    (CounterStyle::Digits, false) => "n",
                    (CounterStyle::Digits, true) => "nf",
                    (CounterStyle::Lower, false) => "a",
                    (CounterStyle::Lower, true) => "af",
                    (CounterStyle::Upper, false) => "A",
                    (CounterStyle::Upper, true) => "AF",
                };
                let mut parts = Vec::new();
                if c.style == CounterStyle::Digits {
                    parts.push(c.width.to_string());
                }
                if (c.start, c.step) != (1, 1) {
                    parts.push(c.start.to_string());
                }
                if c.step != 1 {
                    parts.push(c.step.to_string());
                }
                let usual = parts.is_empty() || parts == ["1"] && c.style == CounterStyle::Digits;
                with(name, &parts.join(","), usual)
            }
            Block::Date(source, format) => {
                let name = match source {
                    DateSource::Modified => "date",
                    DateSource::Created => "created",
                    DateSource::ExifTaken => "exif.date",
                    DateSource::Taken => "taken",
                };
                with(name, format, format == DEFAULT_DATE_FORMAT)
            }
            Block::Exif(field) => match field {
                ExifField::Make => "{exif.make}",
                ExifField::Model => "{exif.model}",
                ExifField::Width => "{exif.width}",
                ExifField::Height => "{exif.height}",
            }
            .into(),
            Block::Id3(field) => match field {
                Id3Field::Title => "{id3.title}",
                Id3Field::Artist => "{id3.artist}",
                Id3Field::Album => "{id3.album}",
                Id3Field::AlbumArtist => "{id3.albumartist}",
                Id3Field::Genre => "{id3.genre}",
                Id3Field::Year => "{id3.year}",
            }
            .into(),
            Block::Track(width) => with("id3.track", &width.to_string(), *width == 2),
            Block::Image(field) => match field {
                ImageField::Width => "{image.width}",
                ImageField::Height => "{image.height}",
                ImageField::Size => "{image}",
            }
            .into(),
            Block::Blank { label, value } => {
                format!("{{?{}={}}}", token_text(label), token_text(value))
            }
        }
    }
}

impl Template {
    pub(crate) fn parse(source: &str) -> Result<Self, TemplateError> {
        let blocks = parse_template(source)?;
        for block in &blocks {
            if let Block::Blank { label, value } = block
                && value.trim().is_empty()
            {
                return Err(TemplateError::Unfilled(label.clone()));
            }
        }
        Ok(Template { blocks })
    }

    pub(crate) fn needs(&self, needs: &mut MetaNeeds) {
        for block in &self.blocks {
            match block {
                Block::Date(DateSource::ExifTaken | DateSource::Taken, _) | Block::Exif(_) => {
                    needs.exif = true;
                }
                Block::Id3(_) | Block::Track(_) => needs.id3 = true,
                Block::Image(_) => needs.image = true,
                _ => {}
            }
        }
    }

    pub(crate) fn has_counter(&self) -> bool {
        self.blocks.iter().any(|b| matches!(b, Block::Counter(_)))
    }

    /// Expands the template. The error names the token whose value is missing.
    pub(crate) fn render(&self, ctx: &Context<'_>) -> Result<String, &'static str> {
        let mut out = String::new();
        for block in &self.blocks {
            match block {
                Block::Text(text) => out.push_str(text),
                Block::Name => out.push_str(ctx.name),
                Block::Original => out.push_str(ctx.original),
                Block::Extension => out.push_str(ctx.extension),
                Block::Parent(level) => match ctx.parents.get(level.wrapping_sub(1)) {
                    Some(name) => out.push_str(name),
                    // An item in the root of a drive has no folder to name.
                    None if *level == 1 => {}
                    None => return Err("parent"),
                },
                Block::Size => out.push_str(&ctx.meta.size.to_string()),
                Block::Counter(counter) => {
                    let index = if counter.per_folder {
                        ctx.folder_index
                    } else {
                        ctx.index
                    };
                    let value = counter_value(counter.start, counter.step, index).ok_or("n")?;
                    out.push_str(&counter_text(value, counter).ok_or("a")?);
                }
                Block::Date(source, format) => {
                    let taken = || ctx.meta.exif.as_ref().and_then(|e| e.taken);
                    let date = match source {
                        DateSource::Modified => ctx.meta.modified.ok_or("modified")?,
                        DateSource::Created => ctx.meta.created.ok_or("created")?,
                        DateSource::ExifTaken => taken().ok_or("exif.date")?,
                        DateSource::Taken => taken().or(ctx.meta.modified).ok_or("taken")?,
                    };
                    out.push_str(&format_date(date, format).ok_or("date")?);
                }
                Block::Exif(field) => {
                    let exif = ctx.meta.exif.as_ref().ok_or("exif")?;
                    let value = match field {
                        ExifField::Make => exif.make.clone().ok_or("exif.make")?,
                        ExifField::Model => exif.model.clone().ok_or("exif.model")?,
                        ExifField::Width => exif.width.ok_or("exif.width")?.to_string(),
                        ExifField::Height => exif.height.ok_or("exif.height")?.to_string(),
                    };
                    out.push_str(&sanitise_value(&value).ok_or("exif")?);
                }
                Block::Id3(field) => {
                    let id3 = ctx.meta.id3.as_ref().ok_or("id3")?;
                    let value = match field {
                        Id3Field::Title => id3.title.clone().ok_or("id3.title")?,
                        Id3Field::Artist => id3.artist.clone().ok_or("id3.artist")?,
                        Id3Field::Album => id3.album.clone().ok_or("id3.album")?,
                        Id3Field::AlbumArtist => {
                            id3.album_artist.clone().ok_or("id3.albumartist")?
                        }
                        Id3Field::Genre => id3.genre.clone().ok_or("id3.genre")?,
                        Id3Field::Year => id3.year.ok_or("id3.year")?.to_string(),
                    };
                    out.push_str(&sanitise_value(&value).ok_or("id3")?);
                }
                Block::Track(width) => {
                    let track = ctx
                        .meta
                        .id3
                        .as_ref()
                        .and_then(|t| t.track)
                        .ok_or("id3.track")?;
                    out.push_str(&pad_number(i64::from(track), *width));
                }
                Block::Image(field) => {
                    let (width, height) = ctx.meta.image.ok_or("image")?;
                    out.push_str(&match field {
                        ImageField::Width => width.to_string(),
                        ImageField::Height => height.to_string(),
                        ImageField::Size => format!("{width}x{height}"),
                    });
                }
                Block::Blank { value, .. } => out.push_str(value.trim()),
            }
        }
        Ok(out)
    }

    /// A pattern for names this template may have made earlier, capturing the
    /// value of its first counter, and that counter.
    pub(crate) fn series(&self) -> Option<(String, Counter)> {
        let mut pattern = String::from("^");
        let mut found = None;
        for block in &self.blocks {
            match block {
                Block::Text(text) => pattern.push_str(&regex::escape(text)),
                Block::Blank { value, .. } => pattern.push_str(&regex::escape(value.trim())),
                Block::Counter(counter) => {
                    let value = match counter.style {
                        CounterStyle::Digits => r"\d+",
                        _ => "[a-z]+",
                    };
                    if found.is_none() {
                        pattern.push_str(&format!("({value})"));
                        found = Some(*counter);
                    } else {
                        pattern.push_str(value);
                    }
                }
                Block::Date(_, format) => {
                    let sample = DateTime::new(2000, 11, 22, 13, 44, 55, 0).ok()?;
                    for c in format_date(sample, format)?.chars() {
                        match c {
                            c if c.is_ascii_digit() => pattern.push_str(r"\d"),
                            c if c.is_alphabetic() => pattern.push_str(r"\w*"),
                            c => pattern.push_str(&regex::escape(&c.to_string())),
                        }
                    }
                }
                Block::Image(ImageField::Size) => pattern.push_str(r"\d+x\d+"),
                Block::Image(_) | Block::Size | Block::Track(_) => pattern.push_str(r"\d+"),
                _ => pattern.push_str(".*?"),
            }
        }
        pattern.push('$');
        found.map(|counter| (pattern, counter))
    }
}

pub(crate) fn counter_value(start: i64, step: i64, index: usize) -> Option<i64> {
    let index = i64::try_from(index).ok()?;
    step.checked_mul(index)?.checked_add(start)
}

pub(crate) fn pad_number(value: i64, width: usize) -> String {
    let width = width.min(MAX_PADDING);
    if value < 0 {
        format!("-{:0width$}", value.unsigned_abs())
    } else {
        format!("{value:0width$}")
    }
}

/// 1 is a, 26 is z, 27 is aa. There is nothing before a.
fn letters(value: i64) -> Option<String> {
    let mut rest = u64::try_from(value).ok().filter(|v| *v > 0)?;
    let mut out = Vec::new();
    while rest > 0 {
        rest -= 1;
        out.push(b'a' + (rest % 26) as u8);
        rest /= 26;
    }
    out.reverse();
    String::from_utf8(out).ok()
}

fn counter_text(value: i64, counter: &Counter) -> Option<String> {
    match counter.style {
        CounterStyle::Digits => Some(pad_number(value, counter.width)),
        CounterStyle::Lower => letters(value),
        CounterStyle::Upper => letters(value).map(|l| l.to_ascii_uppercase()),
    }
}

/// The value written in an existing name, if this counter could have written it.
pub(crate) fn read_counter(text: &str, counter: &Counter) -> Option<i64> {
    match counter.style {
        CounterStyle::Digits => {
            let filled = text.len() == counter.width.max(1);
            if text.len() < counter.width || (!filled && text.starts_with('0')) {
                return None;
            }
            text.parse().ok()
        }
        _ => text.bytes().try_fold(0i64, |sum, b| {
            let digit = i64::from(b.to_ascii_lowercase().checked_sub(b'a')?) + 1;
            sum.checked_mul(26)?.checked_add(digit)
        }),
    }
}

pub(crate) fn format_date(date: DateTime, format: &str) -> Option<String> {
    strtime::format(format, date).ok()
}

/// Text read from a file's tags is untrusted: keep it from forming a path or an
/// illegal name. Returns `None` if nothing usable is left.
pub(crate) fn sanitise_value(value: &str) -> Option<String> {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']);
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

fn parse_token(body: &str) -> Result<Block, TemplateError> {
    if let Some(blank) = body.strip_prefix('?') {
        let (label, value) = blank.split_once('=').unwrap_or((blank, ""));
        return Ok(Block::Blank {
            label: label.trim().to_string(),
            value: value.to_string(),
        });
    }
    let (key, argument) = match body.split_once(':') {
        Some((key, argument)) => (key, Some(argument)),
        None => (body, None),
    };
    let bad = || TemplateError::BadArgument(body.to_string());
    let date = |source| -> Result<Block, TemplateError> {
        let format = argument
            .filter(|a| !a.is_empty())
            .unwrap_or(DEFAULT_DATE_FORMAT);
        if !is_valid_date_format(format) {
            return Err(bad());
        }
        Ok(Block::Date(source, format.to_string()))
    };
    let plain = |block| -> Result<Block, TemplateError> {
        match argument {
            None => Ok(block),
            Some(_) => Err(bad()),
        }
    };
    // Only for letters does the case of the token matter.
    let style = match key.trim() {
        "A" | "AF" => CounterStyle::Upper,
        "a" | "af" => CounterStyle::Lower,
        _ => CounterStyle::Digits,
    };
    let key = key.trim().to_ascii_lowercase();
    match key.as_str() {
        "name" => plain(Block::Name),
        "orig" => plain(Block::Original),
        "ext" => plain(Block::Extension),
        "parent" => match argument {
            None => Ok(Block::Parent(1)),
            Some(level) => level
                .trim()
                .parse()
                .ok()
                .filter(|l| (1..=MAX_LEVELS).contains(l))
                .map(Block::Parent)
                .ok_or_else(bad),
        },
        "size" => plain(Block::Size),
        "n" | "nf" | "a" | "af" => parse_counter(style, key.ends_with('f'), argument, body),
        "date" | "modified" => date(DateSource::Modified),
        "created" => date(DateSource::Created),
        "taken" => date(DateSource::Taken),
        "exif.date" => date(DateSource::ExifTaken),
        "exif.make" => plain(Block::Exif(ExifField::Make)),
        "exif.model" => plain(Block::Exif(ExifField::Model)),
        "exif.width" => plain(Block::Exif(ExifField::Width)),
        "exif.height" => plain(Block::Exif(ExifField::Height)),
        "image" => plain(Block::Image(ImageField::Size)),
        "image.width" => plain(Block::Image(ImageField::Width)),
        "image.height" => plain(Block::Image(ImageField::Height)),
        "id3.title" => plain(Block::Id3(Id3Field::Title)),
        "id3.artist" => plain(Block::Id3(Id3Field::Artist)),
        "id3.album" => plain(Block::Id3(Id3Field::Album)),
        "id3.albumartist" => plain(Block::Id3(Id3Field::AlbumArtist)),
        "id3.genre" => plain(Block::Id3(Id3Field::Genre)),
        "id3.year" => plain(Block::Id3(Id3Field::Year)),
        "id3.track" => {
            let width = match argument {
                None => 2,
                Some(a) => parse_width(a, body)?,
            };
            Ok(Block::Track(width))
        }
        _ => Err(TemplateError::UnknownToken(body.to_string())),
    }
}

fn parse_width(text: &str, body: &str) -> Result<usize, TemplateError> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|w| *w <= MAX_PADDING)
        .ok_or_else(|| TemplateError::BadArgument(body.to_string()))
}

/// `{n}`, `{n:width}`, `{n:width,start}` or `{n:width,start,step}`; for letters
/// `{a}`, `{a:start}` or `{a:start,step}`.
fn parse_counter(
    style: CounterStyle,
    per_folder: bool,
    argument: Option<&str>,
    body: &str,
) -> Result<Block, TemplateError> {
    let bad = || TemplateError::BadArgument(body.to_string());
    let mut parts = argument.unwrap_or("").split(',').map(str::trim);
    let width = match style {
        CounterStyle::Digits => match parts.next() {
            Some("") | None => 1,
            Some(text) => parse_width(text, body)?,
        },
        _ => 1,
    };
    let mut number = |default: i64| match parts.next() {
        Some("") | None => Ok(default),
        Some(text) => text.parse::<i64>().map_err(|_| bad()),
    };
    let start = number(1)?;
    let step = number(1)?;
    if parts.next().is_some() {
        return Err(bad());
    }
    Ok(Block::Counter(Counter {
        style,
        per_folder,
        width,
        start,
        step,
    }))
}

/// Unknown specifiers and time-zone ones, which a local date cannot fill,
/// both fail when tried on a sample.
pub fn is_valid_date_format(format: &str) -> bool {
    !format.contains(['{', '}'])
        && DateTime::new(2000, 1, 2, 3, 4, 5, 0)
            .is_ok_and(|sample| format_date(sample, format).is_some())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_templates() {
        assert_eq!(
            Template::parse("{name").err(),
            Some(TemplateError::Unclosed)
        );
        assert!(matches!(
            Template::parse("{nope}"),
            Err(TemplateError::UnknownToken(_))
        ));
        assert!(matches!(
            Template::parse("{date:%Q}"),
            Err(TemplateError::BadArgument(_))
        ));
        assert!(matches!(
            Template::parse("{date:%z}"),
            Err(TemplateError::BadArgument(_))
        ));
        assert!(matches!(
            Template::parse("{n:999}"),
            Err(TemplateError::BadArgument(_))
        ));
    }

    #[test]
    fn tag_values_cannot_form_paths() {
        assert_eq!(
            sanitise_value("AC/DC: \"Live\"..").as_deref(),
            Some("AC_DC_ _Live_")
        );
        assert_eq!(sanitise_value(" .. "), None);
    }

    #[test]
    fn blocks_and_text_are_two_ways_to_write_the_same() {
        for source in [
            "{taken}_台南旅行_{n:3}",
            "{orig}{{x}}{name}.{ext}",
            "{parent}-{parent:2} {size}",
            "{n}{n:0}{nf:3}{n:3,10}{n:2,1,5}{a}{A}{af:3}{AF:1,2}",
            "{date:%Y-%m}{created}{exif.date:%H%M}{image}{image.width}",
            "{id3.track:3}{id3.track}{id3.artist}{exif.model}",
            "{?案號=113-01}_{?名稱=}",
        ] {
            let blocks = parse_template(source).expect(source);
            assert_eq!(template_source(&blocks), source);
        }
        // What is typed into a blank cannot break out of it.
        let blank = Block::Blank {
            label: "a=b".into(),
            value: "x}{n}=".into(),
        };
        let again = parse_template(&blank.source()).unwrap();
        assert!(matches!(&again[..], [Block::Blank { label, value }]
            if label == "ab" && value == "xn"));
    }

    #[test]
    fn letters_count_past_z_and_back() {
        for (value, text) in [(1, "a"), (26, "z"), (27, "aa"), (52, "az"), (703, "aaa")] {
            assert_eq!(letters(value).as_deref(), Some(text));
            let counter = Counter {
                style: CounterStyle::Lower,
                ..Counter::default()
            };
            assert_eq!(read_counter(text, &counter), Some(value));
        }
        assert_eq!(letters(0), None);
    }

    #[test]
    fn numbers_count_only_if_this_counter_could_have_written_them() {
        let three = Counter {
            width: 3,
            ..Counter::default()
        };
        assert_eq!(read_counter("007", &three), Some(7));
        assert_eq!(read_counter("1234", &three), Some(1234));
        assert_eq!(read_counter("07", &three), None);
        assert_eq!(read_counter("0007", &three), None);
    }

    #[test]
    fn a_blank_must_be_filled() {
        assert_eq!(
            Template::parse("{?案號=}_{n}").err(),
            Some(TemplateError::Unfilled("案號".into()))
        );
        assert!(Template::parse("{?案號=A1}").is_ok());
    }
}
