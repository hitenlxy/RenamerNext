//! Full-width / half-width conversion.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidthOptions {
    pub alphanumeric: bool,
    pub symbols: bool,
    pub space: bool,
    pub katakana: bool,
}

impl Default for WidthOptions {
    fn default() -> Self {
        WidthOptions {
            alphanumeric: true,
            symbols: true,
            space: true,
            katakana: false,
        }
    }
}

/// Offset between U+FF01..U+FF5E and U+0021..U+007E.
const FULL_OFFSET: u32 = 0xFEE0;
const IDEOGRAPHIC_SPACE: char = '\u{3000}';

/// Full-width counterparts of U+FF61..=U+FF9F, in order.
const KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";
const HALF_KANA_FIRST: u32 = 0xFF61;
const DAKUTEN: char = '\u{FF9E}';
const HANDAKUTEN: char = '\u{FF9F}';

/// Characters that may not appear in a Windows file name. Their full-width
/// forms are left alone so that conversion never produces an illegal name.
fn is_forbidden_in_names(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

fn voiced(base: char) -> Option<char> {
    let c = base as u32;
    match base {
        'ウ' => Some('ヴ'),
        'ワ' => Some('ヷ'),
        'ヲ' => Some('ヺ'),
        'カ' | 'キ' | 'ク' | 'ケ' | 'コ' | 'サ' | 'シ' | 'ス' | 'セ' | 'ソ' | 'タ' | 'チ'
        | 'ツ' | 'テ' | 'ト' | 'ハ' | 'ヒ' | 'フ' | 'ヘ' | 'ホ' => char::from_u32(c + 1),
        _ => None,
    }
}

fn semi_voiced(base: char) -> Option<char> {
    match base {
        'ハ' | 'ヒ' | 'フ' | 'ヘ' | 'ホ' => char::from_u32(base as u32 + 2),
        _ => None,
    }
}

fn half_kana_for(full: char) -> Option<char> {
    KANA.chars()
        .position(|c| c == full)
        .and_then(|i| char::from_u32(HALF_KANA_FIRST + i as u32))
}

pub fn to_half_width(text: &str, options: WidthOptions) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let code = c as u32;
        if (0xFF01..=0xFF5E).contains(&code) {
            let half = char::from_u32(code - FULL_OFFSET).unwrap_or(c);
            let wanted = if half.is_ascii_alphanumeric() {
                options.alphanumeric
            } else {
                options.symbols && !is_forbidden_in_names(half)
            };
            out.push(if wanted { half } else { c });
        } else if c == IDEOGRAPHIC_SPACE && options.space {
            out.push(' ');
        } else if options.katakana && (0x3001..=0x30FF).contains(&code) {
            push_half_kana(&mut out, c);
        } else {
            out.push(c);
        }
    }
    out
}

fn push_half_kana(out: &mut String, c: char) {
    if let Some(half) = half_kana_for(c) {
        out.push(half);
        return;
    }
    // A voiced kana becomes its half-width base followed by the sound mark.
    for base in KANA.chars() {
        let mark = if voiced(base) == Some(c) {
            DAKUTEN
        } else if semi_voiced(base) == Some(c) {
            HANDAKUTEN
        } else {
            continue;
        };
        if let Some(half) = half_kana_for(base) {
            out.push(half);
            out.push(mark);
            return;
        }
    }
    out.push(c);
}

pub fn to_full_width(text: &str, options: WidthOptions) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let code = c as u32;
        if (0x21..=0x7E).contains(&code) {
            let wanted = if c.is_ascii_alphanumeric() {
                options.alphanumeric
            } else {
                options.symbols
            };
            let full = char::from_u32(code + FULL_OFFSET).unwrap_or(c);
            out.push(if wanted { full } else { c });
        } else if c == ' ' && options.space {
            out.push(IDEOGRAPHIC_SPACE);
        } else if options.katakana && (HALF_KANA_FIRST..=0xFF9F).contains(&code) {
            let index = (code - HALF_KANA_FIRST) as usize;
            let base = KANA.chars().nth(index).unwrap_or(c);
            let combined = match chars.peek() {
                Some(&DAKUTEN) => voiced(base),
                Some(&HANDAKUTEN) => semi_voiced(base),
                _ => None,
            };
            match combined {
                Some(kana) => {
                    chars.next();
                    out.push(kana);
                }
                None => out.push(base),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_round_trip() {
        let options = WidthOptions::default();
        let full = to_full_width("Ab 12-_", options);
        assert_eq!(full, "Ａｂ　１２－＿");
        assert_eq!(to_half_width(&full, options), "Ab 12-_");
    }

    #[test]
    fn never_creates_forbidden_characters() {
        let kept = "：／＼＊？＂＜＞｜";
        assert_eq!(to_half_width(kept, WidthOptions::default()), kept);
    }

    #[test]
    fn katakana_with_sound_marks() {
        let options = WidthOptions {
            katakana: true,
            ..Default::default()
        };
        assert_eq!(to_full_width("ｶﾞﾊﾟｳﾞｱﾝ", options), "ガパヴアン");
        assert_eq!(to_half_width("ガパヴアン", options), "ｶﾞﾊﾟｳﾞｱﾝ");
        assert_eq!(to_half_width("中文ひら", options), "中文ひら");
    }

    #[test]
    fn options_are_respected() {
        let letters_only = WidthOptions {
            alphanumeric: true,
            symbols: false,
            space: false,
            katakana: false,
        };
        assert_eq!(to_half_width("Ａ－　ア", letters_only), "A－　ア");
    }
}
