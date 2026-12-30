//! Simplified and Traditional Chinese, offline, with OpenCC's word lists.
//!
//! At every position the longest known word wins, so 头发 becomes 頭髮 while
//! 发现 becomes 發現.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChineseVariant {
    /// Traditional characters as used in Taiwan.
    #[default]
    Taiwan,
    /// Also Taiwan's vocabulary: 软件 becomes 軟體.
    TaiwanPhrases,
    Simplified,
}

struct Dictionary {
    words: HashMap<&'static str, &'static str>,
    /// Longest key, in characters.
    longest: usize,
}

macro_rules! list {
    ($name:literal) => {
        include_str!(concat!("../data/opencc/", $name, ".txt"))
    };
}

/// `key<TAB>value value…`; the first value is the usual one.
fn entries(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(key, values)| Some((key, values.split_whitespace().next()?)))
}

impl Dictionary {
    /// Earlier lists take precedence over later ones.
    fn new(lists: &[&'static str]) -> Dictionary {
        let mut words = HashMap::new();
        for list in lists {
            for (key, value) in entries(list) {
                words.entry(key).or_insert(value);
            }
        }
        let longest = words.keys().map(|k| k.chars().count()).max().unwrap_or(0);
        Dictionary { words, longest }
    }

    fn convert(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            if first.is_ascii() {
                out.push(first);
                rest = &rest[1..];
                continue;
            }
            let mut ends: Vec<usize> = rest
                .char_indices()
                .take(self.longest)
                .map(|(i, c)| i + c.len_utf8())
                .collect();
            let found = loop {
                let Some(end) = ends.pop() else { break None };
                if let Some(value) = self.words.get(&rest[..end]) {
                    break Some((end, *value));
                }
            };
            match found {
                Some((end, value)) => {
                    out.push_str(value);
                    rest = &rest[end..];
                }
                None => {
                    out.push(first);
                    rest = &rest[first.len_utf8()..];
                }
            }
        }
        out
    }
}

static TO_TRADITIONAL: LazyLock<Dictionary> =
    LazyLock::new(|| Dictionary::new(&[list!("STPhrases"), list!("STCharacters")]));
static TAIWAN_PHRASES: LazyLock<Dictionary> =
    LazyLock::new(|| Dictionary::new(&[list!("TWPhrases")]));
static TAIWAN_FORMS: LazyLock<Dictionary> =
    LazyLock::new(|| Dictionary::new(&[list!("TWVariants")]));
static FROM_TAIWAN: LazyLock<Dictionary> =
    LazyLock::new(|| Dictionary::new(&[list!("TWVariantsRevPhrases"), list!("TWVariantsRev")]));
static TO_SIMPLIFIED: LazyLock<Dictionary> =
    LazyLock::new(|| Dictionary::new(&[list!("TSPhrases"), list!("TSCharacters")]));

/// Characters that only simplified text uses. 后 and 里 are not among them:
/// they are also correct in traditional text.
static SIMPLIFIED_ONLY: LazyLock<HashSet<char>> = LazyLock::new(|| {
    let mut traditional = HashSet::new();
    let mut simplified = HashSet::new();
    for line in list!("STCharacters")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        if let Some((key, values)) = line.split_once('\t') {
            simplified.extend(key.chars());
            traditional.extend(values.chars());
        }
    }
    for (key, _) in entries(list!("TSCharacters")) {
        traditional.extend(key.chars());
    }
    simplified.retain(|c| !traditional.contains(c));
    simplified
});

/// Whether the text is certainly, at least in part, simplified Chinese.
pub fn has_simplified(text: &str) -> bool {
    !text.is_ascii() && text.chars().any(|c| SIMPLIFIED_ONLY.contains(&c))
}

/// Text without any character that is only simplified is left alone when
/// converting to traditional: 皇后 and 台北 must not change.
pub fn convert_chinese(text: &str, to: ChineseVariant) -> String {
    if text.is_ascii() {
        return text.to_string();
    }
    match to {
        ChineseVariant::Simplified => TO_SIMPLIFIED.convert(&FROM_TAIWAN.convert(text)),
        _ if !has_simplified(text) => text.to_string(),
        ChineseVariant::Taiwan => TAIWAN_FORMS.convert(&TO_TRADITIONAL.convert(text)),
        ChineseVariant::TaiwanPhrases => {
            TAIWAN_FORMS.convert(&TAIWAN_PHRASES.convert(&TO_TRADITIONAL.convert(text)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_decide_between_characters() {
        let taiwan = |text| convert_chinese(text, ChineseVariant::Taiwan);
        assert_eq!(taiwan("头发与发现"), "頭髮與發現");
        assert_eq!(taiwan("会议记录_干部名单 2024"), "會議記錄_幹部名單 2024");
        assert_eq!(taiwan("里面的面条"), "裡面的麵條");
        assert_eq!(taiwan("软件"), "軟件");
        assert_eq!(
            convert_chinese("软件视频", ChineseVariant::TaiwanPhrases),
            "軟體影片"
        );
    }

    #[test]
    fn traditional_text_is_not_touched() {
        for text in [
            "皇后在公里外",
            "台北旅行",
            "只有余先生",
            "松山機場",
            "a.txt",
            "😀👨‍👩‍👧",
        ] {
            assert!(!has_simplified(text), "{text}");
            assert_eq!(convert_chinese(text, ChineseVariant::TaiwanPhrases), text);
        }
    }

    #[test]
    fn traditional_to_simplified() {
        let simplified = |text| convert_chinese(text, ChineseVariant::Simplified);
        assert_eq!(simplified("臺灣頭髮與發現"), "台湾头发与发现");
        assert_eq!(simplified("會議記錄 😀.v2"), "会议记录 😀.v2");
    }
}
