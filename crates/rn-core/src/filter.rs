//! The wildcard filter that decides which names are listed.

use regex::{Regex, RegexBuilder};

/// Masks such as `*.jpg;*.png`, separated by `;`. `*` stands for any run of
/// characters and `?` for one. A mask without either matches every name that
/// contains it. Letter case is ignored, as Windows does for file names.
pub struct NameFilter(Masks);

enum Masks {
    Everything,
    Pattern(Regex),
    /// The masks were too long to compile; listing nothing is the safe answer.
    Nothing,
}

impl NameFilter {
    pub fn new(masks: &str) -> NameFilter {
        let mut alternatives = Vec::new();
        for mask in masks.split(';').map(str::trim).filter(|m| !m.is_empty()) {
            // Windows also lets `*.*` stand for names that have no dot.
            if mask == "*" || mask == "*.*" {
                return NameFilter(Masks::Everything);
            }
            alternatives.push(translate(mask));
        }
        if alternatives.is_empty() {
            return NameFilter(Masks::Everything);
        }
        let pattern = RegexBuilder::new(&alternatives.join("|"))
            .case_insensitive(true)
            .dot_matches_new_line(true)
            .size_limit(2 << 20)
            .build();
        NameFilter(pattern.map_or(Masks::Nothing, Masks::Pattern))
    }

    pub fn matches(&self, name: &str) -> bool {
        match &self.0 {
            Masks::Everything => true,
            Masks::Pattern(regex) => regex.is_match(name),
            Masks::Nothing => false,
        }
    }
}

fn translate(mask: &str) -> String {
    if !mask.contains(['*', '?']) {
        return regex::escape(mask);
    }
    let mut out = String::from("^(?:");
    for c in mask.chars() {
        match c {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            c => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    out.push_str(")$");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed<'a>(masks: &str, names: &[&'a str]) -> Vec<&'a str> {
        let filter = NameFilter::new(masks);
        names
            .iter()
            .copied()
            .filter(|n| filter.matches(n))
            .collect()
    }

    const NAMES: [&str; 5] = ["IMG_1.JPG", "img_2.png", "筆記.txt", "a[1].txt", "README"];

    #[test]
    fn masks_select_by_name() {
        assert_eq!(listed("*.jpg", &NAMES), ["IMG_1.JPG"]);
        assert_eq!(
            listed(" *.jpg ; *.PNG ", &NAMES),
            ["IMG_1.JPG", "img_2.png"]
        );
        assert_eq!(listed("IMG_?.*", &NAMES), ["IMG_1.JPG", "img_2.png"]);
        // Without wildcards the text may appear anywhere.
        assert_eq!(listed("img", &NAMES), ["IMG_1.JPG", "img_2.png"]);
        assert_eq!(listed("筆", &NAMES), ["筆記.txt"]);
        // Characters that mean something to a regex are only themselves.
        assert_eq!(listed("a[1]*", &NAMES), ["a[1].txt"]);
        assert_eq!(listed(".txt", &NAMES), ["筆記.txt", "a[1].txt"]);
    }

    #[test]
    fn empty_and_catch_all_masks_list_everything() {
        for masks in ["", " ; ", "*", "*.*", "*.jpg;*.*"] {
            assert_eq!(listed(masks, &NAMES), NAMES, "{masks:?}");
        }
    }
}
