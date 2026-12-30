use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    #[default]
    Upper,
    Lower,
    /// First letter of every word upper case, the rest lower case.
    Title,
    /// First letter upper case, the rest lower case.
    Sentence,
    Swap,
}

pub fn convert_case(text: &str, mode: CaseMode) -> String {
    match mode {
        CaseMode::Upper => text.to_uppercase(),
        CaseMode::Lower => text.to_lowercase(),
        CaseMode::Title => capitalise(text, true),
        CaseMode::Sentence => capitalise(text, false),
        CaseMode::Swap => text
            .chars()
            .flat_map(|c| {
                if c.is_uppercase() {
                    c.to_lowercase().collect::<Vec<_>>()
                } else if c.is_lowercase() {
                    c.to_uppercase().collect()
                } else {
                    vec![c]
                }
            })
            .collect(),
    }
}

fn capitalise(text: &str, every_word: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at_word_start = true;
    let mut seen_letter = false;
    for c in text.chars() {
        if c.is_alphanumeric() || c == '\'' || c == '’' {
            let upper = at_word_start && (every_word || !seen_letter);
            if upper {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            at_word_start = false;
            seen_letter = true;
        } else {
            out.push(c);
            at_word_start = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_sentence_case() {
        assert_eq!(
            convert_case("hELLO wORLD_foo-bar (baz)", CaseMode::Title),
            "Hello World_Foo-Bar (Baz)"
        );
        assert_eq!(
            convert_case("hELLO wORLD", CaseMode::Sentence),
            "Hello world"
        );
        assert_eq!(convert_case("don't stop", CaseMode::Title), "Don't Stop");
    }

    #[test]
    fn swap_keeps_non_cased_characters() {
        assert_eq!(convert_case("AbC中文😀1", CaseMode::Swap), "aBc中文😀1");
    }
}
