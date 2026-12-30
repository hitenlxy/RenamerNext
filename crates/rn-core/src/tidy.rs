//! Clean-up of names: brackets, copy marks, web addresses, separators, digits.
//!
//! None of these ever returns an empty text for a name that had one: a file
//! called `[2024]` or `001` keeps its name rather than losing it.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::rules::Occurrence;

fn built_in(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the built-in pattern is valid")
}

/// Endings such as `name - Copy (2)`, `name - 複製` and `name (3)`.
static COPY_SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    built_in(r"(?i)(\s*-\s*(copy|複製|副本|拷貝|复制|拷贝)(\s*\(\d+\))?|\s*[(（]\d+[)）])$")
});

/// Endings Windows gives shortcuts, and the prefix older versions used.
static SHORTCUT_MARK: LazyLock<Regex> = LazyLock::new(|| {
    built_in(r"(?i)(\s*-\s*(shortcut|捷徑|快捷方式)(\s*\(\d+\))?$|^shortcut to\s+)")
});

/// Removes a mark as often as it occurs: `a - Copy - Copy (2)` has two.
fn strip_marks(text: &str, mark: &Regex) -> String {
    let mut text = text.to_string();
    loop {
        match mark.replace(&text, "") {
            Cow::Owned(shorter) if !shorter.trim().is_empty() && shorter != text => text = shorter,
            _ => return text,
        }
    }
}

pub(crate) fn remove_copy_marks(text: &str) -> String {
    strip_marks(text, &COPY_SUFFIX)
}

pub(crate) fn remove_shortcut_marks(text: &str) -> String {
    strip_marks(text, &SHORTCUT_MARK)
}

pub(crate) fn has_copy_mark(text: &str) -> bool {
    remove_copy_marks(text) != text
}

/// A web address. `:` and `/` cannot be in a file name, so programs write `_`
/// or a full-width form for them. Without `http` or `www` the ending has to be
/// a well-known one.
static WEB_ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    built_in(concat!(
        r"(?i)(?:https?[:：_]*[/／_]{2,}(?:[a-z0-9-]+\.)+[a-z]{2,10}",
        r"|www\.(?:[a-z0-9-]+\.)+[a-z]{2,10}",
        r"|(?:[a-z0-9-]+\.)+(?:com|net|org|info|xyz|edu|gov|idv)(?:\.[a-z]{2})?)",
    ))
});

fn is_joint(c: char) -> bool {
    matches!(c, ' ' | '\u{3000}' | '_' | '-' | '.' | '@' | '＿' | '－')
}

pub(crate) fn remove_urls(text: &str) -> String {
    let mut out = text.to_string();
    let mut from = 0;
    while let Some(found) = WEB_ADDRESS.find_at(&out, from) {
        let before = out[..found.start()].chars().next_back();
        let after = out[found.end()..].chars().next();
        let part_of_word =
            |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
        if part_of_word(before) || part_of_word(after) {
            from = found.end();
            continue;
        }
        let (mut start, mut end) = (found.start(), found.end());
        // Brackets that held nothing else go with it.
        if let (Some(b), Some(a)) = (before, after)
            && let (Some((kind, true)), Some((other, false))) = (bracket(b), bracket(a))
            && kind == other
        {
            start -= b.len_utf8();
            end += a.len_utf8();
        }
        let (head, tail) = (&out[..start], &out[end..]);
        // Of the separators around it one is enough, and none at either end.
        let shorter = if head.trim_matches(is_joint).is_empty() {
            tail.trim_start_matches(is_joint).to_string()
        } else if tail.trim_matches(is_joint).is_empty() {
            head.trim_end_matches(is_joint).to_string()
        } else {
            let tail_joined = tail.starts_with(is_joint);
            let head = if tail_joined && head.ends_with(is_joint) {
                head.trim_end_matches(is_joint)
            } else {
                head
            };
            format!("{head}{tail}")
        };
        if shorter.is_empty() {
            return out;
        }
        from = head.len().min(shorter.len());
        while !shorter.is_char_boundary(from) {
            from -= 1;
        }
        out = shorter;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BracketKind {
    Round,
    Square,
    Curly,
    Corner,
}

/// The kind of a bracket and whether it opens.
fn bracket(c: char) -> Option<(BracketKind, bool)> {
    use BracketKind::*;
    Some(match c {
        '(' | '（' => (Round, true),
        ')' | '）' => (Round, false),
        '[' | '［' | '【' | '〔' => (Square, true),
        ']' | '］' | '】' | '〕' => (Square, false),
        '{' | '｛' => (Curly, true),
        '}' | '｝' => (Curly, false),
        '「' | '『' | '《' | '〈' => (Corner, true),
        '」' | '』' | '》' | '〉' => (Corner, false),
        _ => return None,
    })
}

/// The outermost complete pairs of the wanted kinds, brackets included.
pub(crate) fn bracket_pairs(text: &str, wanted: &dyn Fn(BracketKind) -> bool) -> Vec<Range<usize>> {
    let mut open: Vec<(BracketKind, usize)> = Vec::new();
    let mut pairs: Vec<Range<usize>> = Vec::new();
    for (at, c) in text.char_indices() {
        let Some((kind, opens)) = bracket(c).filter(|(kind, _)| wanted(*kind)) else {
            continue;
        };
        if opens {
            open.push((kind, at));
        } else if let Some(i) = open.iter().rposition(|(k, _)| *k == kind) {
            let start = open[i].1;
            open.truncate(i);
            // Pairs inside this one are covered by it.
            pairs.retain(|p| p.start < start);
            pairs.push(start..at + c.len_utf8());
        }
    }
    pairs
}

pub(crate) fn remove_brackets(
    text: &str,
    wanted: &dyn Fn(BracketKind) -> bool,
    keep_content: bool,
) -> String {
    let pairs = bracket_pairs(text, wanted);
    if pairs.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for pair in pairs {
        out.push_str(&text[at..pair.start]);
        at = pair.end;
        if keep_content {
            let inner = &text[pair.clone()];
            let mut marks = inner.chars();
            marks.next();
            marks.next_back();
            out.push_str(&remove_brackets(marks.as_str(), wanted, true));
        } else if out.ends_with([' ', '_', '-'])
            && text[at..].starts_with(out.chars().next_back().unwrap_or(' '))
        {
            // "a [x] b" becomes "a b", not "a  b".
            at += 1;
        }
    }
    out.push_str(&text[at..]);
    let out = if keep_content { &out } else { out.trim() };
    if out.trim_matches(is_joint).is_empty() {
        text.to_string()
    } else {
        out.to_string()
    }
}

pub(crate) fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous = false;
    for c in text.chars() {
        let space = c == ' ' || c == '\u{3000}';
        if !(space && previous) {
            out.push(c);
        }
        previous = space;
    }
    out
}

pub(crate) fn collapse_separators(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous = None;
    for c in text.chars() {
        if !(matches!(c, '_' | '-' | '.') && previous == Some(c)) {
            out.push(c);
        }
        previous = Some(c);
    }
    out
}

pub(crate) fn unify_separators(text: &str, chosen: impl Fn(char) -> bool, to: &str) -> String {
    let is_target = |c: char| to.chars().eq([c]);
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |out: &mut String, run: &mut String| {
        if run.chars().any(&chosen) {
            out.push_str(to);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        // The target next to a converted one merges with it.
        if chosen(c) || is_target(c) {
            run.push(c);
        } else {
            flush(&mut out, &mut run);
            out.push(c);
        }
    }
    flush(&mut out, &mut run);
    out
}

pub(crate) fn trim_digits(text: &str, start: bool, end: bool, separators: bool) -> String {
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    let mut rest = text;
    if start {
        let shorter = rest.trim_start_matches(digit);
        if shorter.len() < rest.len() {
            rest = shorter;
            if separators {
                rest = rest.trim_start_matches(is_joint);
            }
        }
    }
    if end {
        let shorter = rest.trim_end_matches(digit);
        if shorter.len() < rest.len() {
            rest = shorter;
            if separators {
                rest = rest.trim_end_matches(is_joint);
            }
        }
    }
    if rest.trim_matches(is_joint).is_empty() {
        text.to_string()
    } else {
        rest.to_string()
    }
}

/// Runs of ASCII digits.
pub(crate) fn numbers(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at].is_ascii_digit() {
            let start = at;
            while at < bytes.len() && bytes[at].is_ascii_digit() {
                at += 1;
            }
            found.push(start..at);
        } else {
            at += 1;
        }
    }
    found
}

pub(crate) fn pad_numbers(text: &str, width: usize, occurrence: Occurrence) -> String {
    let found = numbers(text);
    let chosen: &[Range<usize>] = match (occurrence, found.len()) {
        (_, 0) => return text.to_string(),
        (Occurrence::All, _) => &found,
        (Occurrence::First, _) => &found[..1],
        (Occurrence::Last, n) => &found[n - 1..],
    };
    let mut out = String::with_capacity(text.len() + width);
    let mut at = 0;
    for range in chosen {
        out.push_str(&text[at..range.start]);
        for _ in range.len()..width.min(32) {
            out.push('0');
        }
        out.push_str(&text[range.clone()]);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// One spelling per format. Lower case, without the dot.
pub(crate) fn unify_extension(extension: &str) -> String {
    let lower = extension.to_lowercase();
    match lower.as_str() {
        "jpeg" | "jpe" | "jfif" => "jpg",
        "tiff" => "tif",
        "htm" => "html",
        "mpeg" | "mpe" => "mpg",
        "midi" => "mid",
        "yml" => "yaml",
        _ => return lower,
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_addresses() {
        for (before, after) in [
            ("www.example.com_電影名稱", "電影名稱"),
            ("電影名稱 - www.example.com.tw", "電影名稱"),
            ("[www.example.com] 電影 01", "電影 01"),
            ("https___site.example.org_報告", "報告"),
            ("a_example.net_b", "a_b"),
            ("a example.com b www.x.tv c", "a b c"),
            // Not addresses.
            ("v1.2.com3", "v1.2.com3"),
            ("報告.final", "報告.final"),
            ("dotcom company", "dotcom company"),
            // Nothing else would be left.
            ("www.example.com", "www.example.com"),
        ] {
            assert_eq!(remove_urls(before), after, "{before}");
        }
    }

    #[test]
    fn brackets_nest_and_may_be_incomplete() {
        let round = &|k| k == BracketKind::Round;
        let square = &|k| k == BracketKind::Square;
        assert_eq!(
            remove_brackets("電影 (2024 (HD)) 片段", round, false),
            "電影 片段"
        );
        assert_eq!(
            remove_brackets("[字幕組]【第一季】片名_01[1080p]", square, false),
            "片名_01"
        );
        assert_eq!(remove_brackets("a (b] c", &|_| true, false), "a (b] c");
        assert_eq!(remove_brackets("a ((b) c", round, false), "a ( c");
        assert_eq!(remove_brackets("（全形)混用", round, false), "混用");
        assert_eq!(remove_brackets("[2024]", square, false), "[2024]");
        assert_eq!(
            remove_brackets("[a (b)] c", &|_| true, true),
            "a b c",
            "only the marks"
        );
        assert_eq!(remove_brackets("👨‍👩‍👧[x]é", square, false), "👨‍👩‍👧é");
    }

    #[test]
    fn marks_of_copies_and_shortcuts() {
        assert_eq!(remove_copy_marks("報告 - 複製 (3)"), "報告");
        assert_eq!(remove_copy_marks("a - Copy - Copy (2)"), "a");
        assert_eq!(remove_copy_marks("(1)"), "(1)");
        assert_eq!(remove_shortcut_marks("記事本 - 捷徑 (2)"), "記事本");
        assert_eq!(remove_shortcut_marks("Shortcut to Notes"), "Notes");
        assert!(has_copy_mark("a (2)") && !has_copy_mark("a (2024版)"));
    }

    #[test]
    fn separators_and_digits() {
        let any = |c| matches!(c, ' ' | '-' | '.');
        assert_eq!(unify_separators("a b - c.._d", any, "_"), "a_b_c_d");
        // A target that stands alone is not touched.
        assert_eq!(unify_separators("a__b c", any, "_"), "a__b_c");
        assert_eq!(collapse_separators("a__b--c..d_-e"), "a_b-c.d_-e");
        assert_eq!(trim_digits("01 - 歌名 2", true, false, true), "歌名 2");
        assert_eq!(trim_digits("01 - 歌名 2", true, true, false), " - 歌名 ");
        assert_eq!(trim_digits("2024", true, true, true), "2024");
        assert_eq!(pad_numbers("第1話 v2", 2, Occurrence::First), "第01話 v2");
        assert_eq!(pad_numbers("a1b22", 3, Occurrence::All), "a001b022");
        assert_eq!(pad_numbers("a1b1234", 3, Occurrence::Last), "a1b1234");
        assert_eq!(unify_extension("JPEG"), "jpg");
    }
}
