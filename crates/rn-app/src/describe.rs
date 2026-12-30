//! Says in words what a rule does, and what the study of the names found.

use rn_config::Language;
use rn_core::{
    Action, Block, BracketKind, CaseMode, ChineseVariant, CounterStyle, DateSource, ExifField,
    Existing, ExtensionMode, Finding, Id3Field, ImageField, NormalForm, Note, NumberOrder,
    Numbering, Occurrence, Position, Question, Rule, Target, Unsupported, parse_template,
};

use crate::i18n::Strings;

fn pick(language: Language, zh: impl Into<String>, en: impl Into<String>) -> String {
    match language {
        Language::ZhTw => zh.into(),
        Language::En => en.into(),
    }
}

fn place(language: Language, position: Position) -> String {
    match position {
        Position::Start | Position::FromStart(0) => pick(language, "開頭", "at the start"),
        Position::End | Position::FromEnd(0) => pick(language, "結尾", "at the end"),
        Position::FromStart(n) => pick(
            language,
            format!("第 {n} 字之後"),
            format!("after {n} characters"),
        ),
        Position::FromEnd(n) => pick(
            language,
            format!("倒數第 {n} 字之前"),
            format!("before the last {n} characters"),
        ),
    }
}

/// Text with tokens in words, or in quotation marks if it is just text.
fn inserted(language: Language, text: &str) -> String {
    match parse_template(text) {
        Ok(blocks) if blocks.iter().any(|b| !matches!(b, Block::Text(_))) => {
            let blocks: Vec<String> = blocks.iter().map(|b| block_text(language, b)).collect();
            blocks.join(match language {
                Language::ZhTw => "＋",
                Language::En => " + ",
            })
        }
        Ok(blocks) => {
            let text: String = blocks
                .iter()
                .map(|b| match b {
                    Block::Text(text) => text.as_str(),
                    _ => "",
                })
                .collect();
            pick(language, format!("「{text}」"), format!("“{text}”"))
        }
        Err(_) => pick(language, format!("「{text}」"), format!("“{text}”")),
    }
}

/// Expressions the program itself writes, in words.
fn known_pattern(
    language: Language,
    target: Target,
    pattern: &str,
    replacement: &str,
) -> Option<String> {
    let p = |zh: &str, en: &str| Some(pick(language, zh, en));
    let bare = pattern.strip_prefix('^').and_then(|p| p.strip_suffix('$'));
    if target == Target::Extension
        && let Some(from) = bare.filter(|b| b.chars().all(char::is_alphanumeric))
    {
        return Some(pick(
            language,
            format!("副檔名 {from} 改為 {replacement}"),
            format!("Extension {from} to {replacement}"),
        ));
    }
    match pattern {
        _ if !replacement.is_empty() => None,
        r"\d+" => p("移除所有數字", "Remove all digits"),
        r"\D+" => p("只保留數字", "Keep only digits"),
        r"\p{Han}+" => p("移除所有中文字", "Remove all Chinese characters"),
        r"[^\p{Han}]+" => p("只保留中文字", "Keep only Chinese characters"),
        "[A-Za-z]+" => p("移除所有英文字母", "Remove all Latin letters"),
        _ if pattern.contains("Extended_Pictographic") => p("移除表情符號", "Remove emoji"),
        _ => None,
    }
}

/// The characters a positional rule means.
fn stretch(language: Language, skip: usize, count: usize, from_end: bool) -> String {
    let (first, last) = (skip + 1, skip + count);
    match (from_end, skip) {
        (false, 0) => pick(language, format!("前 {count} 字"), format!("first {count}")),
        (true, 0) => pick(
            language,
            format!("最後 {count} 字"),
            format!("last {count}"),
        ),
        (false, _) => pick(
            language,
            format!("第 {first}–{last} 字"),
            format!("characters {first}–{last}"),
        ),
        (true, _) => pick(
            language,
            format!("倒數第 {first}–{last} 字"),
            format!("characters {first}–{last} from the end"),
        ),
    }
}

fn marks(round: bool, square: bool, curly: bool, corner: bool) -> String {
    let mut shown = Vec::new();
    for (wanted, mark) in [
        (round, "( )"),
        (square, "[ ]【 】"),
        (curly, "{ }"),
        (corner, "「 」《 》"),
    ] {
        if wanted {
            shown.push(mark);
        }
    }
    shown.join(" ")
}

/// A block's short name, as shown on it.
pub fn block_text(language: Language, block: &Block) -> String {
    let p = |zh: &str, en: &str| pick(language, zh, en);
    match block {
        Block::Text(text) if text.is_empty() => p("自訂文字", "Text"),
        Block::Text(text) if text.trim().is_empty() => p("空格", "Space"),
        Block::Text(text) => text.clone(),
        Block::Name => p("檔名", "Name"),
        Block::Original => p("原始檔名", "Original name"),
        Block::Extension => p("副檔名", "Extension"),
        Block::Parent(1) => p("資料夾", "Folder"),
        Block::Parent(2) => p("上層資料夾", "Folder above"),
        Block::Parent(level) => pick(
            language,
            format!("上 {level} 層資料夾"),
            format!("Folder {level} up"),
        ),
        Block::Size => p("檔案大小", "File size"),
        Block::Counter(counter) => match counter.style {
            CounterStyle::Digits => {
                let width = counter.width.min(12);
                let number = format!("{:0width$}", counter.start);
                pick(
                    language,
                    format!("流水號 {number}"),
                    format!("No. {number}"),
                )
            }
            CounterStyle::Lower => p("字母 a", "Letter a"),
            CounterStyle::Upper => p("字母 A", "Letter A"),
        },
        Block::Date(source, _) => match source {
            DateSource::Modified => p("修改日期", "Modified"),
            DateSource::Created => p("建立日期", "Created"),
            DateSource::Taken => p("拍攝日期", "Date taken"),
            DateSource::ExifTaken => p("拍攝日期（限 EXIF）", "Date taken (EXIF only)"),
        },
        Block::Exif(field) => match field {
            ExifField::Make => p("相機廠牌", "Camera make"),
            ExifField::Model => p("相機型號", "Camera model"),
            ExifField::Width => p("EXIF 寬度", "EXIF width"),
            ExifField::Height => p("EXIF 高度", "EXIF height"),
        },
        Block::Id3(field) => match field {
            Id3Field::Title => p("曲名", "Song title"),
            Id3Field::Artist => p("演出者", "Artist"),
            Id3Field::Album => p("專輯", "Album"),
            Id3Field::AlbumArtist => p("專輯演出者", "Album artist"),
            Id3Field::Genre => p("曲風", "Genre"),
            Id3Field::Year => p("年份", "Year"),
        },
        Block::Track(_) => p("曲目編號", "Track number"),
        Block::Image(field) => match field {
            ImageField::Size => p("圖片解析度", "Picture size"),
            ImageField::Width => p("圖片寬度", "Picture width"),
            ImageField::Height => p("圖片高度", "Picture height"),
        },
        Block::Blank { label, value } if value.trim().is_empty() => {
            pick(language, format!("〔{label}〕"), format!("[{label}]"))
        }
        Block::Blank { value, .. } => value.trim().to_string(),
    }
}

/// What a block stands for, where its name leaves a question.
pub(crate) fn block_help(s: &'static Strings, block: &Block) -> &'static str {
    match block {
        Block::Text(_) => s.block_help_text,
        Block::Name => s.block_help_name,
        Block::Original => s.block_help_original,
        Block::Extension => s.block_help_extension,
        Block::Parent(_) => s.block_help_parent,
        Block::Counter(_) => s.block_help_counter,
        Block::Date(DateSource::Taken, _) => s.block_help_taken,
        Block::Date(DateSource::ExifTaken, _) => s.block_help_exif_date,
        Block::Date(..) => s.block_help_date,
        Block::Blank { .. } => s.block_help_blank,
        Block::Image(_) => s.block_help_image,
        Block::Exif(_) | Block::Id3(_) | Block::Track(_) => s.block_help_tag,
        Block::Size => s.block_help_size,
    }
}

/// How the numbers run, unless it is the usual way.
fn numbering_text(language: Language, numbering: &Numbering) -> String {
    let p = |zh: &str, en: &str| pick(language, zh, en);
    let mut text = match numbering.order {
        NumberOrder::List => String::new(),
        NumberOrder::Name => p("，依檔名排序", ", by name"),
        NumberOrder::Created => p("，依建立日期排序", ", by date created"),
        NumberOrder::Modified => p("，依修改日期排序", ", by date modified"),
        NumberOrder::Taken => p("，依拍攝日期排序", ", by date taken"),
    };
    if numbering.descending {
        text += &p("，由後往前", ", backwards");
    }
    text += &match numbering.existing {
        Existing::Ignore => String::new(),
        Existing::Continue => p("，接續既有編號", ", after existing numbers"),
        Existing::FillGaps => p("，填補缺號", ", filling gaps"),
    };
    text
}

pub fn rule_text(language: Language, rule: &Rule) -> String {
    let p = |zh: String, en: String| pick(language, zh, en);
    let text = match &rule.action {
        Action::Replace {
            find,
            replace,
            occurrence,
            ..
        } => {
            let which = match occurrence {
                Occurrence::All => String::new(),
                Occurrence::First => pick(language, "第一個", "first "),
                Occurrence::Last => pick(language, "最後一個", "last "),
            };
            p(
                format!("將{which}「{find}」改為「{replace}」"),
                format!("Replace {which}“{find}” with “{replace}”"),
            )
        }
        Action::RemoveText { text, .. } => p(format!("移除「{text}」"), format!("Remove “{text}”")),
        Action::Wildcard {
            pattern,
            replacement,
            ..
        } => p(
            format!("萬用字元「{pattern}」→「{replacement}」"),
            format!("Wildcard “{pattern}” → “{replacement}”"),
        ),
        Action::Regex {
            pattern,
            replacement,
            ..
        } => {
            if let Some(text) = known_pattern(language, rule.target, pattern, replacement) {
                return text;
            }
            p(
                format!("正規表示式「{pattern}」→「{replacement}」"),
                format!("Regex “{pattern}” → “{replacement}”"),
            )
        }
        Action::AddText { text, position } => {
            let at = place(language, *position);
            let text = inserted(language, text);
            p(format!("在{at}插入{text}"), format!("Insert {text} {at}"))
        }
        Action::Delete {
            skip,
            count,
            from_end,
        } => {
            let part = stretch(language, *skip, *count, *from_end);
            p(format!("刪除{part}"), format!("Delete {part}"))
        }
        Action::Keep {
            skip,
            count,
            from_end,
        } => {
            let part = stretch(language, *skip, *count, *from_end);
            p(format!("只保留{part}"), format!("Keep only {part}"))
        }
        Action::Number {
            start,
            step,
            padding,
            position,
            per_folder,
            numbering,
            ..
        } => {
            let at = place(language, *position);
            let folder = if *per_folder {
                pick(language, "，每個資料夾重新編號", ", restarting per folder")
            } else {
                String::new()
            };
            let by = if *step == 1 {
                String::new()
            } else {
                p(format!("，間隔 {step}"), format!(", step {step}"))
            };
            let first = format!("{start:0padding$}", padding = (*padding).min(32));
            let order = numbering_text(language, numbering);
            p(
                format!("在{at}加上編號，從 {first} 起{by}{folder}{order}"),
                format!("Number {at} from {first}{by}{folder}{order}"),
            )
        }
        Action::Case { mode } => match mode {
            CaseMode::Upper => pick(language, "英文轉大寫", "UPPER CASE"),
            CaseMode::Lower => pick(language, "英文轉小寫", "lower case"),
            CaseMode::Title => pick(language, "每個單字首字母大寫", "Title Case"),
            CaseMode::Sentence => pick(language, "僅首字母大寫", "Sentence case"),
            CaseMode::Swap => pick(language, "大小寫互換", "Swap case"),
        },
        Action::Width { to_full, .. } => {
            if *to_full {
                pick(language, "半形轉全形", "Half-width to full-width")
            } else {
                pick(language, "全形轉半形", "Full-width to half-width")
            }
        }
        Action::Extension { mode, value } => match mode {
            ExtensionMode::Lower => pick(language, "副檔名轉小寫", "Extension to lower case"),
            ExtensionMode::Upper => pick(language, "副檔名轉大寫", "Extension to upper case"),
            ExtensionMode::Unify => {
                pick(language, "統一副檔名寫法", "Usual spelling of extensions")
            }
            ExtensionMode::Replace => p(
                format!("副檔名改為「{value}」"),
                format!("Change extension to “{value}”"),
            ),
            ExtensionMode::Append => p(
                format!("附加副檔名「{value}」"),
                format!("Append extension “{value}”"),
            ),
            ExtensionMode::Remove => pick(language, "移除副檔名", "Remove extension"),
        },
        Action::Template {
            template,
            numbering,
        } => {
            let order = numbering_text(language, numbering);
            match parse_template(template) {
                Ok(blocks) => {
                    let blocks: Vec<String> =
                        blocks.iter().map(|b| block_text(language, b)).collect();
                    p(
                        format!("組合名稱：{}{order}", blocks.join("＋")),
                        format!("Build: {}{order}", blocks.join(" + ")),
                    )
                }
                Err(_) => p(
                    format!("組合名稱「{template}」"),
                    format!("Build “{template}”"),
                ),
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
            let mut parts = Vec::new();
            for (wanted, zh, en) in [
                (*remove_urls, "移除網址", "remove web addresses"),
                (*remove_copy_suffix, "移除複製標記", "remove copy marks"),
                (
                    *remove_shortcut_suffix,
                    "移除捷徑標記",
                    "remove shortcut marks",
                ),
                (
                    *collapse_separators,
                    "合併重複符號",
                    "collapse repeated separators",
                ),
                (*collapse_spaces, "合併重複空白", "collapse spaces"),
                (*trim, "移除首尾空白", "trim spaces"),
            ] {
                if wanted {
                    parts.push(pick(language, zh, en));
                }
            }
            parts.join(match language {
                Language::ZhTw => "、",
                Language::En => ", ",
            })
        }
        Action::RemoveAffix { prefix, suffix, .. } => {
            let mut parts = Vec::new();
            if !prefix.is_empty() {
                parts.push(p(
                    format!("移除開頭的「{prefix}」"),
                    format!("Remove “{prefix}” from the start"),
                ));
            }
            if !suffix.is_empty() {
                parts.push(p(
                    format!("移除結尾的「{suffix}」"),
                    format!("Remove “{suffix}” from the end"),
                ));
            }
            parts.join(match language {
                Language::ZhTw => "、",
                Language::En => "; ",
            })
        }
        Action::Cut {
            marker,
            after,
            include_marker,
            ..
        } => {
            let too = if *include_marker {
                pick(language, "（含本身）", " and the text itself")
            } else {
                String::new()
            };
            if *after {
                p(
                    format!("移除「{marker}」之後的文字{too}"),
                    format!("Remove what follows “{marker}”{too}"),
                )
            } else {
                p(
                    format!("移除「{marker}」之前的文字{too}"),
                    format!("Remove what precedes “{marker}”{too}"),
                )
            }
        }
        Action::Brackets {
            round,
            square,
            curly,
            corner,
            keep_content,
        } => {
            let marks = marks(*round, *square, *curly, *corner);
            if *keep_content {
                p(
                    format!("移除 {marks} 符號，保留內容"),
                    format!("Remove the marks {marks}"),
                )
            } else {
                p(
                    format!("移除 {marks} 及其內容"),
                    format!("Remove {marks} and their content"),
                )
            }
        }
        Action::TrimDigits { start, end, .. } => match (start, end) {
            (true, false) => pick(language, "移除開頭數字", "Remove the leading number"),
            (false, true) => pick(language, "移除結尾數字", "Remove the trailing number"),
            _ => pick(
                language,
                "移除開頭與結尾數字",
                "Remove leading and trailing numbers",
            ),
        },
        Action::Separators {
            space,
            underscore,
            hyphen,
            dot,
            to,
        } => {
            let named = |c: &str| match c {
                " " => pick(language, "空格", "spaces"),
                c => format!("「{c}」"),
            };
            let from: Vec<String> = [(space, " "), (underscore, "_"), (hyphen, "-"), (dot, ".")]
                .into_iter()
                .filter(|(wanted, _)| **wanted)
                .map(|(_, c)| named(c))
                .collect();
            let from = if from.len() == 1 {
                from[0].clone()
            } else {
                pick(language, "分隔符號", "Separators")
            };
            let to = named(to);
            match to.as_str() {
                "「」" => p(format!("移除{from}"), format!("Remove {from}")),
                _ => p(format!("{from}統一為{to}"), format!("{from} to {to}")),
            }
        }
        Action::PadNumbers { width, .. } => p(
            format!("名稱中的數字補零至 {width} 位"),
            format!("Pad numbers to {width} digits"),
        ),
        Action::Normalize { form } => match form {
            NormalForm::Nfc => pick(language, "Unicode 正規化（NFC）", "Unicode NFC"),
            NormalForm::Nfkc => pick(language, "Unicode 相容正規化（NFKC）", "Unicode NFKC"),
        },
        Action::Chinese { to } => match to {
            ChineseVariant::Taiwan => pick(language, "簡體轉繁體", "Simplified to Traditional"),
            ChineseVariant::TaiwanPhrases => pick(
                language,
                "簡體轉繁體（台灣用語）",
                "Simplified to Traditional (Taiwan wording)",
            ),
            ChineseVariant::Simplified => pick(language, "繁體轉簡體", "Traditional to Simplified"),
        },
    };
    match rule.target {
        // Extension rules always mean the extension.
        _ if matches!(rule.action, Action::Extension { .. }) => text,
        Target::Stem => text,
        Target::Extension => text + &pick(language, "（副檔名）", " (extension)"),
        Target::Full => text + &pick(language, "（完整名稱）", " (full name)"),
    }
}

/// What to ask when an instruction can mean several things.
pub fn question_text(language: Language, question: Question) -> String {
    let p = |zh: &str, en: &str| pick(language, zh, en);
    match question {
        Question::Brackets => p("括號要怎麼處理？", "What about the brackets?"),
        Question::WhichNumbers => p("要移除哪裡的數字？", "Which numbers?"),
        Question::WhichSpaces => p("要怎麼處理空白？", "Which spaces?"),
        Question::WhichDate => p("要用哪一種日期？", "Which date?"),
        Question::Where => p("要加在哪裡？", "Where should it go?"),
        Question::ThisText => p(
            "文字沒有加引號，請確認是否為這個意思：",
            "The text has no quotation marks. Is this what you mean?",
        ),
        Question::HowManyDigits => p("要補到幾位數？", "How many digits?"),
        Question::WhichCase => p("要轉成哪一種？", "Which letter case?"),
        Question::AllTheSame => p(
            "所有檔案會變成同一個名稱，要加上編號嗎？",
            "Every file would get the same name. Number them?",
        ),
    }
}

pub fn unsupported_text(language: Language, reason: Unsupported) -> String {
    let p = |zh: &str, en: &str| pick(language, zh, en);
    match reason {
        Unsupported::DeletesFiles => p(
            "本程式只改名稱，不會刪除檔案。",
            "This program only renames; it never deletes files.",
        ),
        Unsupported::MovesFiles => p(
            "本程式只改名稱，不會移動、複製或壓縮檔案。",
            "This program only renames; it does not move, copy or compress files.",
        ),
        Unsupported::Condition => p(
            "指令不支援條件。請先用清單上方的「篩選」或勾選挑出要改的檔案。",
            "Conditions are not supported. Use the filter or the ticks to choose the files first.",
        ),
        Unsupported::OrderOnly => p(
            "只提到順序，沒有提到編號。請加上「從 001 開始編號」之類的說明。",
            "This gives an order but asks for no numbers.",
        ),
    }
}

pub fn finding_text(language: Language, finding: &Finding) -> String {
    let p = |zh: &str, en: &str| pick(language, zh, en);
    match finding {
        Finding::CommonPrefix(text) => pick(
            language,
            format!("移除共同開頭「{text}」"),
            format!("Remove the shared start “{text}”"),
        ),
        Finding::CommonSuffix(text) => pick(
            language,
            format!("移除共同結尾「{text}」"),
            format!("Remove the shared ending “{text}”"),
        ),
        Finding::Brackets(kind) => match kind {
            BracketKind::Round => p("移除 ( ) 及其內容", "Remove ( ) and content"),
            BracketKind::Square => p("移除 [ ]【 】及其內容", "Remove [ ] and content"),
            BracketKind::Curly => p("移除 { } 及其內容", "Remove { } and content"),
            BracketKind::Corner => p("移除「 」《 》及其內容", "Remove 「 」《 》 and content"),
        },
        Finding::CopyMarks => p("移除複製標記", "Remove copy marks"),
        Finding::ShortcutMarks => p("移除捷徑標記", "Remove shortcut marks"),
        Finding::WebAddresses => p("移除網址", "Remove web addresses"),
        Finding::ExtraSpaces => p("清理首尾與重複空白", "Tidy spaces"),
        Finding::RepeatedSeparators => p("合併重複的分隔符號", "Collapse repeated separators"),
        Finding::MixedSeparators => p("空格與底線混用，統一為「_」", "Use “_” instead of spaces"),
        Finding::FullWidth => p("全形英數與符號轉半形", "Full-width to half-width"),
        Finding::Decomposed => p(
            "修正分離的重音字元（NFC）",
            "Compose accented letters (NFC)",
        ),
        Finding::Simplified => p("簡體轉繁體", "Simplified to Traditional"),
        Finding::LetterCase => p(
            "大小寫不一致，統一為小寫",
            "Mixed letter case: use lower case",
        ),
        Finding::UnevenNumbers(width) => pick(
            language,
            format!("流水號補零至 {width} 位"),
            format!("Pad numbers to {width} digits"),
        ),
        Finding::ExtensionSpelling => p("統一副檔名寫法", "Usual spelling of extensions"),
    }
}

pub fn note_text(language: Language, note: &Note) -> String {
    match note {
        Note::MissingNumbers { series, missing } => {
            let list: Vec<String> = missing.iter().map(u64::to_string).collect();
            let list = list.join(match language {
                Language::ZhTw => "、",
                Language::En => ", ",
            });
            pick(
                language,
                format!("「{series}」缺少編號：{list}"),
                format!("“{series}” lacks the numbers {list}"),
            )
        }
        Note::Similar { groups, example } => {
            let example = example.join(" ／ ");
            pick(
                language,
                format!("{groups} 組名稱很相似，整理後可能重複：{example}"),
                format!("{groups} groups of similar names may collide once tidied: {example}"),
            )
        }
        Note::Repeated { groups, example } => pick(
            language,
            format!("{groups} 個名稱出現在多個資料夾：{example}"),
            format!("{groups} names occur in several folders: {example}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_in_words() {
        let zh = |rule: &Rule| rule_text(Language::ZhTw, rule);
        let delete = |skip, count, from_end| {
            Rule::new(Action::Delete {
                skip,
                count,
                from_end,
            })
        };
        assert_eq!(zh(&delete(0, 4, false)), "刪除前 4 字");
        assert_eq!(zh(&delete(2, 3, false)), "刪除第 3–5 字");
        assert_eq!(zh(&delete(0, 2, true)), "刪除最後 2 字");
        let insert = Rule::new(Action::AddText {
            text: "甲".into(),
            position: Position::FromStart(0),
        });
        assert_eq!(zh(&insert), "在開頭插入「甲」");
        let number = Rule::new(Action::Number {
            start: 1,
            step: 2,
            padding: 3,
            separator: "_".into(),
            position: Position::End,
            per_folder: true,
            numbering: Numbering {
                existing: Existing::Continue,
                ..Numbering::default()
            },
        });
        assert_eq!(
            zh(&number),
            "在結尾加上編號，從 001 起，間隔 2，每個資料夾重新編號，接續既有編號"
        );
        let build = Rule::new(Action::template("{taken}_台南旅行_{n:3}{?案號=}"));
        assert_eq!(
            zh(&build),
            "組合名稱：拍攝日期＋_台南旅行_＋流水號 001＋〔案號〕"
        );
        let full = Rule::on(
            Target::Full,
            Action::RemoveText {
                text: "x".into(),
                case_sensitive: true,
            },
        );
        assert_eq!(zh(&full), "移除「x」（完整名稱）");
        assert_eq!(rule_text(Language::En, &full), "Remove “x” (full name)");
        let add = |text: &str| {
            Rule::new(Action::AddText {
                text: text.into(),
                position: Position::Start,
            })
        };
        assert_eq!(zh(&add("台南{{1}}_")), "在開頭插入「台南{1}_」");
        assert_eq!(zh(&add("{taken}_")), "在開頭插入拍攝日期＋_");
        let regex = |target, pattern: &str, replacement: &str| {
            Rule::on(
                target,
                Action::Regex {
                    pattern: pattern.into(),
                    replacement: replacement.into(),
                    case_sensitive: false,
                    first_only: true,
                },
            )
        };
        assert_eq!(
            zh(&regex(Target::Extension, "^jpeg$", "jpg")),
            "副檔名 jpeg 改為 jpg"
        );
        assert_eq!(zh(&regex(Target::Stem, r"\d+", "")), "移除所有數字");
        assert_eq!(
            zh(&regex(Target::Stem, r"\d+", "x")),
            r"正規表示式「\d+」→「x」"
        );
    }
}
