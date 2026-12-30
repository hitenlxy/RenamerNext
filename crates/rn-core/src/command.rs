//! Reads instructions written in everyday Chinese and turns them into rules.
//!
//! This is a set of patterns, not a language model: each clause is either
//! understood completely, or the words that were not are reported. Nothing is
//! guessed in silence, and nothing is carried out here.

use std::sync::LazyLock;

use regex::Regex;

use crate::case::CaseMode;
use crate::chinese::ChineseVariant;
use crate::numbering::{Existing, NumberOrder, Numbering};
use crate::rules::{Action, ExtensionMode, NormalForm, Occurrence, Position, Rule, Target};
use crate::template::{Block, Counter, DateSource, template_source};
use crate::width::{WidthOptions, to_half_width};

#[derive(Debug, Clone, PartialEq)]
pub struct Clause {
    /// As the user wrote it.
    pub text: String,
    pub meaning: Meaning,
    /// Words in it that were not understood.
    pub left_over: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Meaning {
    Rules(Vec<Rule>),
    /// It can be read in several ways; the user has to pick one.
    Choice(Question, Vec<Vec<Rule>>),
    /// Understood, but nothing has to be done.
    Nothing,
    Unsupported(Unsupported),
    Unknown,
}

/// What makes a clause ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// With the text inside the brackets, or only the marks?
    Brackets,
    WhichNumbers,
    WhichSpaces,
    WhichDate,
    /// In front or at the end?
    Where,
    /// The text was not in quotation marks. Is this what was meant?
    ThisText,
    HowManyDigits,
    WhichCase,
    /// Every file would get the same name. Number them?
    AllTheSame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    DeletesFiles,
    MovesFiles,
    /// Only some of the files: that is what the filter and the ticks are for.
    Condition,
    /// An order for numbers that nobody asked for.
    OrderOnly,
}

impl Clause {
    /// Whether the user has nothing left to clear up.
    pub fn is_clear(&self) -> bool {
        self.left_over.is_none() && matches!(self.meaning, Meaning::Rules(_) | Meaning::Nothing)
    }
}

/// Reads the clauses of an instruction in turn. `today` is what "today's date"
/// stands for.
pub fn read_command(text: &str, today: &str) -> Vec<Clause> {
    let mut quotes = Vec::new();
    let plain = lift_quotes(text, &mut quotes);
    let mut clauses: Vec<(Phrase, Read)> = Vec::new();
    for parts in join_details(split(&plain)) {
        let texts: Vec<String> = parts
            .iter()
            .map(|part| squeeze(&strip_connectors(part)))
            .collect();
        let mut phrase = Phrase {
            whole: parts.join("，"),
            text: texts.join(DETAIL),
            quotes: &quotes,
        };
        if phrase.rest().is_empty() {
            continue;
        }
        let read = read(&mut phrase, today);
        clauses.push((phrase, read));
    }
    settle_order(&mut clauses);
    clauses
        .into_iter()
        .map(|(phrase, read)| {
            let rest = phrase.rest();
            let meaning = match read {
                Read::Done(meaning) => meaning,
                Read::Order(_) => Meaning::Unsupported(Unsupported::OrderOnly),
            };
            // A clause that is refused as a whole needs no list of words.
            let whole = matches!(meaning, Meaning::Unknown | Meaning::Unsupported(_));
            Clause {
                text: phrase.show(&phrase.whole),
                left_over: (!whole && !rest.is_empty()).then(|| phrase.show(&rest)),
                meaning,
            }
        })
        .collect()
}

/// Puts rules read from several clauses in the order in which they do not get
/// in each other's way: what removes text first, numbers and extensions last.
pub fn arrange(mut rules: Vec<Rule>) -> Vec<Rule> {
    rules.sort_by_key(|rule| rule.action.stage());
    rules
}

enum Read {
    Done(Meaning),
    /// Says only in which order to number.
    Order(Numbering),
}

/// Lets a clause about the order act on the numbers of the nearest clause.
fn settle_order(clauses: &mut Vec<(Phrase<'_>, Read)>) {
    let mut at = 0;
    while at < clauses.len() {
        let Read::Order(order) = clauses[at].1 else {
            at += 1;
            continue;
        };
        let counts = |read: &Read| match read {
            Read::Done(Meaning::Rules(rules)) => rules.iter().any(|r| match &r.action {
                Action::Number { .. } => true,
                Action::Template { template, .. } => crate::template::parse_template(template)
                    .is_ok_and(|b| b.iter().any(|b| matches!(b, Block::Counter(_)))),
                _ => false,
            }),
            _ => false,
        };
        let before = (0..at).rev().find(|&i| counts(&clauses[i].1));
        let behind = (at + 1..clauses.len()).find(|&i| counts(&clauses[i].1));
        let Some(target) = before.or(behind) else {
            at += 1;
            continue;
        };
        if let Read::Done(Meaning::Rules(rules)) = &mut clauses[target].1 {
            for rule in rules {
                if let Action::Number { numbering, .. } | Action::Template { numbering, .. } =
                    &mut rule.action
                {
                    numbering.order = order.order;
                    numbering.descending = order.descending;
                }
            }
        }
        let (phrase, _) = clauses.remove(at);
        let target = if target > at { target - 1 } else { target };
        let whole = &mut clauses[target].0.whole;
        *whole = if target < at {
            format!("{whole}，{}", phrase.whole)
        } else {
            format!("{}，{whole}", phrase.whole)
        };
    }
}

/// A clause being read. What has been understood is taken out of `text`.
struct Phrase<'a> {
    whole: String,
    text: String,
    quotes: &'a [String],
}

/// Stands in place of words already understood.
const TAKEN: &str = "\u{1}";
/// Stands before a clause that adds details.
const DETAIL: &str = "\u{2}";
const FIRST_QUOTE: u32 = 0xE000;
const MAX_QUOTES: usize = 256;

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| fixed($pattern));
        &*RE
    }};
}

fn fixed(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| {
        debug_assert!(false, "{error}");
        Regex::new("$^x").expect("a fixed pattern")
    })
}

// Pieces of the patterns below.
macro_rules! quote {
    () => {
        "[\u{E000}-\u{E0FF}]"
    };
}
macro_rules! word {
    () => {
        "(?:[\u{E000}-\u{E0FF}]|[A-Za-z0-9_.#&+-]+)"
    };
}
macro_rules! count {
    () => {
        "([0-9]+|[一二兩三四五六七八九十]+)"
    };
}
macro_rules! remove {
    () => {
        "(?:移除|刪除|刪掉|刪去|去掉|去除|清除|清理|拿掉|砍掉|消除|清掉|除去|不要|刪)"
    };
}
macro_rules! add {
    () => {
        "(?:加上|加入|加到|加在|插入|新增|補上|放上|放在|附加|添加|加)"
    };
}
macro_rules! into {
    () => {
        "(?:全部|都|一律|統一)*(?:改成|改為|換成|換為|取代成|取代為|替換成|替換為|變成|變為|轉成|轉為|轉換成|轉換為|統一成|統一為|設成|設為|改用|→|->)"
    };
}
macro_rules! characters {
    () => {
        "個?(?:字元|字母|字|碼)"
    };
}
macro_rules! front {
    () => {
        "(?:最前面|最前方|最前|前面|前方|開頭|字首|前綴|檔名前)"
    };
}
macro_rules! back {
    () => {
        "(?:最後面|最後方|最後|後面|後方|結尾|末尾|尾端|尾巴|字尾|後綴|檔名後)"
    };
}
macro_rules! numbers {
    () => {
        "(?:流水編號|流水號|編號|序號|號碼|連號)"
    };
}

impl Phrase<'_> {
    fn has(&self, pattern: &Regex) -> bool {
        pattern.is_match(&self.text)
    }

    /// Takes the first match out and returns its groups.
    fn take(&mut self, pattern: &Regex) -> Option<Vec<Option<String>>> {
        let found = pattern.captures(&self.text)?;
        let groups = found
            .iter()
            .map(|g| g.map(|g| g.as_str().to_string()))
            .collect();
        let range = found.get(0)?.range();
        self.text.replace_range(range, TAKEN);
        Some(groups)
    }

    /// Takes every match out; whether there was one.
    fn drop(&mut self, pattern: &Regex) -> bool {
        let mut any = false;
        while self.take(pattern).is_some() {
            any = true;
        }
        any
    }

    /// The text a word stands for: what was in the quotation marks, or itself.
    fn literal(&self, word: &str) -> String {
        word.chars()
            .map(|c| match self.quoted(c) {
                Some(text) => text.to_string(),
                None => c.to_string(),
            })
            .collect()
    }

    fn quoted(&self, c: char) -> Option<&str> {
        let index = u32::from(c).checked_sub(FIRST_QUOTE)?;
        self.quotes.get(index as usize).map(String::as_str)
    }

    /// The words nobody has taken yet that carry a meaning.
    fn rest(&self) -> String {
        let filler = re!(
            "(?:每一?[張部首份個]|所有|全部)的?(?:照片|相片|圖片|影片|歌曲|音樂|文件)|把|將|請你|請|幫我|幫忙|麻煩|我想要|我想|我要|想要|需要|所有|全部|每一個|每個|每|這些|那些|通通|一律|統一|檔案名稱|主檔名|檔名|名稱|名字|檔案|文字|字樣|字元|內容|裡面|裡頭|部分|東西|自動|進行|並且|以及|就好|即可|一下|一起|一併|英文|單字|字母|符號|標記|都|也|的|掉|了|裡|內|中|上|在|從|用|以|為|成|給|個|字|做|再|先|並|和|與|及|跟|還|又|就|要|吧|啊|喔|呢|是|改|換|轉|有|到"
        );
        let mut rest = filler.replace_all(&self.text, TAKEN).into_owned();
        rest = re!("[\u{1}\u{2}\\s,;:、，；：。.!?！？~]+")
            .replace_all(&rest, " ")
            .into_owned();
        rest.trim().to_string()
    }

    /// Puts the quoted texts back.
    fn show(&self, text: &str) -> String {
        text.chars()
            .map(|c| match self.quoted(c) {
                Some(text) => format!("「{text}」"),
                None => c.to_string(),
            })
            .collect()
    }
}

/// Replaces quoted texts by single private characters, so that nothing in them
/// is taken for part of the instruction. Pairs of brackets are named instead.
fn lift_quotes(text: &str, quotes: &mut Vec<String>) -> String {
    const PAIRS: [(char, char); 6] = [
        ('「', '」'),
        ('『', '』'),
        ('“', '”'),
        ('‘', '’'),
        ('"', '"'),
        ('\'', '\''),
    ];
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let closing = PAIRS.iter().find(|(open, _)| *open == c).map(|p| p.1);
        let end = closing.and_then(|close| Some((after.find(close)?, close.len_utf8())));
        match end {
            Some((0, length)) => {
                out.push_str(if c == '「' || c == '『' {
                    "書名號"
                } else {
                    ""
                });
                rest = &after[length..];
            }
            Some((end, length)) if quotes.len() < MAX_QUOTES => {
                let inner = &after[..end];
                match bracket_name(inner) {
                    Some(name) => out.push_str(name),
                    None => {
                        let index = FIRST_QUOTE + quotes.len() as u32;
                        out.extend(char::from_u32(index));
                        quotes.push(inner.to_string());
                    }
                }
                rest = &after[end + length..];
            }
            _ => {
                // Letters that would be mistaken for a quoted text.
                if !('\u{E000}'..='\u{E0FF}').contains(&c) && (c == '\n' || !c.is_control()) {
                    out.push(c);
                }
                rest = after;
            }
        }
    }
    let half = to_half_width(&out, WidthOptions::default());
    let mut named = half;
    for pair in ["[]", "【】", "()", "{}", "《》"] {
        if let Some(name) = bracket_name(pair) {
            named = named.replace(pair, name);
        }
    }
    named
}

fn bracket_name(pair: &str) -> Option<&'static str> {
    match pair {
        "[]" | "［］" | "【】" | "[ ]" => Some("方括號"),
        "()" | "（）" | "( )" => Some("圓括號"),
        "{}" | "｛｝" | "{ }" => Some("大括號"),
        "《》" => Some("書名號"),
        _ => None,
    }
}

/// Splits at punctuation, and at "and then" where a new instruction follows.
fn split(text: &str) -> Vec<String> {
    let verb = re!(concat!(
        "^(?:把|將|請|從|在|依|按|只|副檔名|檔名|",
        remove!(),
        "|",
        add!(),
        "|改|換|轉|補|編|用|統一|重新)"
    ));
    let own_verb = re!(concat!(
        remove!(),
        "|",
        add!(),
        "|改成|改為|換成|轉成|轉為|編號|補零|保留"
    ));
    let mut parts = vec![String::new()];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        if matches!(c, ',' | '，' | ';' | '；' | '。' | '｡' | '\n' | '!' | '！') {
            parts.push(String::new());
            rest = after;
            continue;
        }
        if let Some(word) = ["然後", "接著", "接下來", "並且", "同時", "再來"]
            .iter()
            .find(|w| rest.starts_with(**w))
        {
            parts.push(String::new());
            rest = &rest[word.len()..];
            continue;
        }
        if matches!(c, '再' | '並') && verb.is_match(after) {
            parts.push(String::new());
            rest = after;
            continue;
        }
        if matches!(c, '、' | '､') {
            // A list of things, unless the next one has a verb of its own and
            // so had this one.
            let next = after
                .split([',', '，', ';', '；', '。', '、', '､', '\n'])
                .next()
                .unwrap_or_default();
            let last = parts.last().map(String::as_str).unwrap_or_default();
            if own_verb.is_match(next) && own_verb.is_match(last) {
                parts.push(String::new());
                rest = after;
                continue;
            }
        }
        if let Some(part) = parts.last_mut() {
            part.push(c);
        }
        rest = after;
    }
    parts
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Puts clauses that only say more about the number, date or text of the
/// clause before them together with it: "add a number, starting at 5".
fn join_details(parts: Vec<String>) -> Vec<Vec<String>> {
    // These need a number to be about: after other text, "number from 5" is a
    // request of its own.
    let counting = re!(concat!(
        "^(?:要|並|就|而且)?(?:",
        "(?:從|由|自)?",
        count!(),
        "號?(?:開始|起算|起)(?:編號|編|算|數)?|",
        "(?:起始值?|起始號碼?|開始號碼)(?:為|是|設為)?[0-9]+|",
        "(?:間隔|每次加|每次增加|每次遞增|每次跳|遞增|相隔)(?:為|是)?",
        count!(),
        "|(?:補足|補到|補成|補滿|補零到|固定|總共|共|用|使用)?",
        count!(),
        "(?:位數|位|碼)(?:數字)?(?:補零)?|(?:不要|不用|不)?補零|",
        "(?:每個|各個|各|不同)資料夾(?:都|分別|各自)*(?:重新|分開|分別|各自|獨立)(?:計算|編號|開始|算)*|",
        "(?:接續|延續|填補|補上|補齊).{0,6}(?:編號|流水號|號碼|缺號|空號)",
        ")$"
    ));
    let detail = re!(concat!(
        "^(?:要|並|就|而且)?(?:",
        "(?:中間|之間)?(?:用|以|使用|加上|加).{1,8}(?:隔開|分隔|分開|連接|區隔|相連)|",
        "(?:不要|不用|不加)(?:加)?(?:分隔符號|分隔|底線|連字號)|",
        "(?:加在|放在|放到|加到|擺在|在)?(?:檔名)?的?(?:",
        front!(),
        "|",
        back!(),
        ")|",
        "(?:由|從)(?:新到舊|舊到新|大到小|小到大)|倒序|反序|遞減|",
        "(?:格式)?(?:為|是|用)?(?:年-月-日|yyyy-mm-dd)(?:格式)?",
        ")$"
    ));
    let number = re!(concat!(numbers!(), "|開始|起算|位數|排序"));
    let about = re!(concat!(numbers!(), "|開始|日期|時間|排序|", add!()));
    let other = re!(concat!(remove!(), "|保留|補零|補足"));
    let mut joined: Vec<Vec<String>> = Vec::new();
    for part in parts {
        let bare = squeeze(&strip_connectors(&part));
        match joined.last_mut() {
            Some(before)
                if !other.is_match(&before[0])
                    && (detail.is_match(&bare) && about.is_match(&before[0])
                        || counting.is_match(&bare) && number.is_match(&before[0])) =>
            {
                before.push(part);
            }
            _ => joined.push(vec![part]),
        }
    }
    joined
}
/// Drops spaces beside Chinese characters, where they mean nothing.
fn squeeze(text: &str) -> String {
    let text = re!("(\\p{Han})\\s+").replace_all(text, "${1}");
    re!("\\s+(\\p{Han})")
        .replace_all(&text, "${1}")
        .into_owned()
}

fn strip_connectors(part: &str) -> String {
    let mut text =
        re!("^(?:首先|先|另外|此外|不過|但是|但|還有|而且|再|並|也|[0-9]+[.)]|第[一二三四五六七八九]步|[: ])+")
            .replace(part, "")
            .into_owned();
    // "Finally", but not "the last three characters".
    if re!("^最後(?:把|將|再|請|加|編|依|按|從|在|用|副|移除|刪|改|轉|補)").is_match(&text)
    {
        text = text["最後".len()..].trim_start_matches('再').to_string();
    }
    text
}

fn number(text: &str) -> Option<usize> {
    if let Ok(value) = text.parse() {
        return Some(value);
    }
    let digit = |c: char| "零一二三四五六七八九".chars().position(|d| d == c);
    let text = text.replace('兩', "二");
    match text.split_once('十') {
        None => {
            let mut chars = text.chars();
            let value = digit(chars.next()?)?;
            chars.next().is_none().then_some(value)
        }
        Some((tens, ones)) => {
            let part = |t: &str, empty: usize| {
                if t.is_empty() {
                    Some(empty)
                } else {
                    let mut chars = t.chars();
                    let value = digit(chars.next()?)?;
                    chars.next().is_none().then_some(value)
                }
            };
            Some(part(tens, 1)? * 10 + part(ones, 0)?)
        }
    }
}

type Groups = Vec<Option<String>>;

fn group(groups: &Groups, index: usize) -> Option<&str> {
    groups.get(index).and_then(|g| g.as_deref())
}

fn group_number(groups: &Groups, index: usize) -> Option<usize> {
    group(groups, index).and_then(number)
}

/// Text to insert, in which braces have no meaning.
fn plain(text: &str) -> String {
    Block::Text(text.to_string()).source()
}

fn one(action: Action) -> Meaning {
    Meaning::Rules(vec![Rule::new(action)])
}

fn read(phrase: &mut Phrase<'_>, today: &str) -> Read {
    if let Some(reason) = refused(phrase) {
        return Read::Done(Meaning::Unsupported(reason));
    }
    // Moving parts of a name about is more than the rules can do.
    if phrase.has(re!("移到|移至|挪到|調到|搬到|對調|調換|互換|交換")) && !phrase.has(re!("大小寫"))
    {
        return Read::Done(Meaning::Unknown);
    }
    let readers: [fn(&mut Phrase<'_>) -> Option<Meaning>; 7] =
        [extension, compose, keep, removal, script, letters, padding];
    for reader in readers {
        if let Some(meaning) = reader(phrase) {
            return Read::Done(meaning);
        }
    }
    if let Some(meaning) = numbering(phrase) {
        return Read::Done(meaning);
    }
    if let Some(order) = take_order(phrase) {
        return Read::Order(order);
    }
    let meaning = date(phrase, today)
        .or_else(|| replacing(phrase))
        .or_else(|| adding(phrase))
        .or_else(|| tidying(phrase));
    Read::Done(meaning.unwrap_or(Meaning::Unknown))
}

fn refused(phrase: &Phrase<'_>) -> Option<Unsupported> {
    let files = re!(concat!(
        remove!(),
        "(?:所有|全部|重複|多餘|這些|那些|空|舊|的)*(?:檔案|資料夾|照片|圖片|影片)$|",
        "(?:檔案|資料夾|照片|圖片|影片)(?:全部|通通|都|給)*",
        remove!(),
        "(?:掉|了)*$"
    ));
    if phrase.has(files) {
        return Some(Unsupported::DeletesFiles);
    }
    let moves = re!(
        "(?:移動|搬移|搬到|移到|移至|複製到|備份到|另存|壓縮|上傳).*(?:資料夾|桌面|磁碟|硬碟|隨身碟|雲端|檔)|(?:移動|搬移|複製|備份|壓縮|上傳)(?:所有|全部|這些)*(?:檔案|資料夾|照片)$"
    );
    if phrase.has(moves) {
        return Some(Unsupported::MovesFiles);
    }
    let condition = re!(
        "如果|假如|假設|只有.+才|只對|只針對|只處理|僅處理|只限|僅限|針對|除了|以外|大於|小於|超過|符合|(?:開頭|結尾)的檔案|包含.+的檔案"
    );
    phrase.has(condition).then_some(Unsupported::Condition)
}

fn extension(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    if phrase.has(re!("副檔名的?(?:之前|前面|前方|前)")) {
        return None;
    }
    let rule = |mode, value: &str| {
        Rule::new(Action::Extension {
            mode,
            value: value.trim_start_matches('.').to_string(),
        })
    };
    let exchange = |from: &str, to: &str| {
        let from = from.trim_start_matches('.');
        Rule::on(
            Target::Extension,
            Action::Regex {
                pattern: format!("^{}$", regex::escape(from)),
                replacement: to.trim_start_matches('.').replace('$', "$$"),
                case_sensitive: false,
                first_only: true,
            },
        )
    };
    let dotted = re!(concat!(
        r"\.([A-Za-z0-9]{1,8})(?:檔|的)?\s*",
        into!(),
        r"\s*\.([A-Za-z0-9]{1,8})"
    ));
    if !phrase.has(re!("副檔名|附檔名|擴展名")) {
        let found = phrase.take(dotted)?;
        let rule = exchange(group(&found, 1)?, group(&found, 2)?);
        return Some(Meaning::Rules(vec![rule]));
    }
    let both = phrase.has(re!("檔名(?:和|與|及|跟|、)(?:副檔名|附檔名|擴展名)"));
    phrase.drop(re!("副檔名|附檔名|擴展名"));
    let with_stem = |mode, case| {
        let mut rules = vec![rule(mode, "")];
        if both {
            rules.insert(0, Rule::new(Action::Case { mode: case }));
        }
        Some(Meaning::Rules(rules))
    };
    phrase.drop(re!("統一(?:改|轉|換|變)"));
    if phrase
        .take(re!(concat!("(?:", into!(), "|轉|用)?(?:全部|都)*小寫")))
        .is_some()
    {
        return with_stem(ExtensionMode::Lower, CaseMode::Lower);
    }
    if phrase
        .take(re!(concat!("(?:", into!(), "|轉|用)?(?:全部|都)*大寫")))
        .is_some()
    {
        return with_stem(ExtensionMode::Upper, CaseMode::Upper);
    }
    let pair = re!(concat!(
        "(",
        word!(),
        ")\\s*",
        into!(),
        "\\s*(",
        word!(),
        ")"
    ));
    if let Some(found) = phrase.take(pair) {
        let from = phrase.literal(group(&found, 1)?);
        let to = phrase.literal(group(&found, 2)?);
        return Some(Meaning::Rules(vec![exchange(&from, &to)]));
    }
    if let Some(found) = phrase.take(re!(concat!(into!(), "\\s*(", word!(), ")"))) {
        let value = phrase.literal(group(&found, 1)?);
        return Some(Meaning::Rules(vec![rule(ExtensionMode::Replace, &value)]));
    }
    if let Some(found) = phrase.take(re!(concat!(add!(), "\\s*(", word!(), ")"))) {
        let value = phrase.literal(group(&found, 1)?);
        return Some(Meaning::Rules(vec![rule(ExtensionMode::Append, &value)]));
    }
    if phrase
        .take(re!(
            "不變|不動|不改|不要改|不要動|不用改|保留|維持(?:原狀|原樣)?"
        ))
        .is_some()
    {
        return Some(Meaning::Nothing);
    }
    if phrase.take(re!(remove!())).is_some() {
        return Some(Meaning::Rules(vec![rule(ExtensionMode::Remove, "")]));
    }
    phrase
        .take(re!("統一(?:格式|寫法)?|一致|標準(?:化|寫法)?|格式"))
        .map(|_| Meaning::Rules(vec![rule(ExtensionMode::Unify, "")]))
}

/// "Name them so-and-so": the whole name is put together anew.
fn compose(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    let start = re!(
        "(?:重新命名|命名|改名|取名)(?:成|為|叫)|叫做|(?:檔名|檔案名稱|名稱|名字)(?:全部|都|統一|一律)*(?:改成|改為|換成|換為|設為|設成|變成|變為|用|使用)"
    );
    // "Name them after the date and a number" has the parts before the verb.
    let named_after = re!(concat!(
        "(?:使用|用|以|依照|按照|依|按)([^\u{2}]+?)",
        "(?:來|去|作為|當作|當成|當)?(?:重新|全部|統一|一律)*命名"
    ));
    let (taken, tail) = if let Some(found) = start.find(&phrase.text) {
        let end = phrase.text[found.end()..]
            .find(DETAIL)
            .map_or(phrase.text.len(), |at| found.end() + at);
        (found.start()..end, found.end()..end)
    } else {
        let found = named_after.captures(&phrase.text)?;
        let parts = found.get(1)?;
        if re!("取代|代替|[換改][成為]|^(?:照)?順?序").is_match(parts.as_str()) {
            return None;
        }
        (found.get(0)?.range(), parts.range())
    };
    // "... in this format" is not part of the name.
    let tail = re!("(?:這種|這樣|這個|此)?的?(?:格式|形式|樣式|樣子)$")
        .replace(&phrase.text[tail], "")
        .into_owned();
    // Letters, widths and scripts are changes to a name, not names.
    if re!("^(?:全部|都)*(?:英文)?(?:大寫|小寫|首字|全形|半形|繁體|簡體|台灣)|^底線$|^空格$")
        .is_match(&tail)
    {
        return None;
    }
    let piece = re!(concat!(
        "^(?:(?P<join>加上|再加|加|\\+|和|與|跟|、|的|\\s+)|",
        "(?P<quote>",
        quote!(),
        ")|",
        "(?P<date>(?:拍攝|拍照|建立|創建|修改|更新)?(?:日期|時間))|",
        "(?P<up>(?:上一層|上層|父)資料夾(?:名稱|名)?)|(?P<folder>資料夾(?:名稱|名)?)|",
        "(?P<name>原(?:始|來|本|有)?的?(?:檔案名稱|檔名|名稱|名字))|",
        "(?:(?P<width>[0-9]+|[一二兩三四五六七八九十]+)位數?的?)?(?P<number>",
        numbers!(),
        ")(?P<sample>[0-9]+)?|",
        "(?P<zeros>0[0-9]+)|",
        "(?P<under>底線|_)|(?P<hyphen>連字號|減號|橫線|-)|(?P<space>空格)|",
        "(?P<ascii>[A-Za-z0-9.#&]+)|(?P<other>[^\\s]))"
    ));
    let mut blocks: Vec<Block> = Vec::new();
    let mut joined = false;
    let mut spelled = false;
    let mut loose = false;
    let mut rest = tail.as_str();
    while let Some(found) = piece.captures(rest) {
        let whole = found.get(0)?;
        rest = &rest[whole.end()..];
        let has = |name: &str| found.name(name).is_some();
        if has("join") {
            joined = true;
            continue;
        }
        let counter = |width: usize, start: i64| {
            Block::Counter(Counter {
                width,
                start,
                ..Counter::default()
            })
        };
        let text = |t: &str| Block::Text(t.to_string());
        let block = if let Some(quote) = found.name("quote") {
            text(&phrase.literal(quote.as_str()))
        } else if let Some(date) = found.name("date") {
            date_block(date.as_str())
        } else if has("up") {
            Block::Parent(2)
        } else if has("folder") {
            Block::Parent(1)
        } else if has("name") {
            Block::Name
        } else if has("number") {
            let sample = found.name("sample").map(|s| s.as_str());
            let width = found.name("width").and_then(|c| number(c.as_str()));
            counter(
                width.or(sample.map(str::len)).unwrap_or(3),
                sample.and_then(|s| s.parse().ok()).unwrap_or(1),
            )
        } else if let Some(zeros) = found.name("zeros") {
            counter(zeros.len(), zeros.as_str().parse().unwrap_or(1))
        } else if has("under") {
            spelled = true;
            text("_")
        } else if has("hyphen") {
            spelled = true;
            text("-")
        } else if has("space") {
            spelled = true;
            text(" ")
        } else {
            loose |= has("other");
            text(whole.as_str())
        };
        match (blocks.last_mut(), &block) {
            // Letter after letter of one word.
            (Some(Block::Text(last)), Block::Text(next)) if !joined || spelled => {
                last.push_str(next);
            }
            _ => blocks.push(block),
        }
        joined = false;
    }
    if blocks.is_empty() {
        return None;
    }
    phrase.text.replace_range(taken, TAKEN);
    let mut numbering = Numbering::default();
    if let Some(counter) = blocks.iter_mut().find_map(|b| match b {
        Block::Counter(counter) => Some(counter),
        _ => None,
    }) {
        let details = take_counting(phrase);
        numbering = details.numbering;
        counter.per_folder = details.per_folder;
        counter.step = details.step;
        counter.width = details.width.unwrap_or(counter.width);
        counter.start = details.start.unwrap_or(counter.start);
    }
    // Every part was listed without saying what goes between them.
    if !spelled {
        let joint = Block::Text(take_joint(phrase).unwrap_or_else(|| "_".into()));
        let separates = |c: Option<char>| c.is_some_and(|c| " _-.".contains(c));
        let mut apart: Vec<Block> = Vec::new();
        for block in blocks {
            // The texts may bring their own separators.
            let separated = matches!(apart.last(), Some(Block::Text(t)) if separates(t.chars().last()))
                || matches!(&block, Block::Text(t) if separates(t.chars().next()));
            if !apart.is_empty() && !separated {
                apart.push(joint.clone());
            }
            apart.push(block);
        }
        blocks = apart;
    }
    let live = blocks.iter().any(|b| !matches!(b, Block::Text(_)));
    let template = |blocks: &[Block]| {
        vec![Rule::new(Action::Template {
            template: template_source(blocks),
            numbering,
        })]
    };
    if !live {
        blocks.push(Block::Text("_".into()));
        blocks.push(Block::Counter(Counter {
            width: 3,
            ..Counter::default()
        }));
        return Some(Meaning::Choice(
            Question::AllTheSame,
            vec![template(&blocks)],
        ));
    }
    Some(if loose {
        Meaning::Choice(Question::ThisText, vec![template(&blocks)])
    } else {
        Meaning::Rules(template(&blocks))
    })
}

fn date_block(words: &str) -> Block {
    let source = if words.starts_with("修改") || words.starts_with("更新") {
        DateSource::Modified
    } else if words.starts_with("建立") || words.starts_with("創建") {
        DateSource::Created
    } else {
        DateSource::Taken
    };
    let format = if words.ends_with("時間") {
        "%Y%m%d_%H%M%S"
    } else {
        "%Y%m%d"
    };
    Block::Date(source, format.into())
}

/// A span of characters counted from one end: how many to skip, how many to
/// take, and whether from the end.
/// The letters meant by their place, as a rule that keeps or removes them.
fn take_place(phrase: &mut Phrase<'_>, keep: bool) -> Option<Action> {
    let act = |keep: bool, (skip, count, from_end): (usize, usize, bool)| {
        if keep {
            Action::Keep {
                skip,
                count,
                from_end,
            }
        } else {
            Action::Delete {
                skip,
                count,
                from_end,
            }
        }
    };
    // "The three letters after the second one".
    if let Some(found) = phrase.take(re!(concat!(
        "[第前]",
        count!(),
        characters!(),
        "(?:之|的)?後(?:面|方)?的?",
        count!(),
        characters!()
    ))) {
        let place = (group_number(&found, 1)?, group_number(&found, 2)?, false);
        return Some(act(keep, place));
    }
    // "What follows the fifth letter": keeping that is deleting the start.
    if let Some(found) = phrase.take(re!(concat!(
        "[第前]",
        count!(),
        characters!(),
        "(?:之|的)?(前|後)(?:面|方)?的?(?:所有|全部|其他|其餘)?(?:文字|內容|字|部分|東西)?"
    ))) {
        let at = group_number(&found, 1)?;
        let after = group(&found, 2) == Some("後");
        let start = if after { at } else { at.checked_sub(1)? };
        return (start > 0).then(|| act(keep != after, (0, start, false)));
    }
    take_span(phrase).map(|place| act(keep, place))
}
fn take_span(phrase: &mut Phrase<'_>) -> Option<(usize, usize, bool)> {
    if let Some(found) = phrase.take(re!(concat!(
        "第?",
        count!(),
        "(?:",
        characters!(),
        ")?(?:到|至|~|-)第?",
        count!(),
        characters!()
    ))) {
        let (from, to) = (group_number(&found, 1)?, group_number(&found, 2)?);
        return (from > 0 && to >= from).then_some((from - 1, to - from + 1, false));
    }
    if let Some(found) = phrase.take(re!(concat!(
        "第",
        count!(),
        characters!(),
        "(?:開始|起)的?",
        count!(),
        characters!()
    ))) {
        let (from, length) = (group_number(&found, 1)?, group_number(&found, 2)?);
        return (from > 0).then_some((from - 1, length, false));
    }
    if let Some(found) = phrase.take(re!(concat!("第", count!(), characters!()))) {
        let at = group_number(&found, 1)?;
        return (at > 0).then_some((at - 1, 1, false));
    }
    if let Some(found) = phrase.take(re!(concat!(
        "(?:",
        front!(),
        "|前)的?",
        count!(),
        characters!()
    ))) {
        return Some((0, group_number(&found, 1)?, false));
    }
    let found = phrase.take(re!(concat!(
        "(?:",
        back!(),
        "|後|末)的?",
        count!(),
        characters!()
    )))?;
    Some((0, group_number(&found, 1)?, true))
}

fn keep(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    phrase
        .take(re!("(?:只|僅)(?:要|需)?(?:保留|留下|留)|^(?:請|把)?保留"))
        .as_ref()?;
    if phrase
        .take(re!(
            "副檔名|原(?:始|來|本|有)?的?(?:檔案名稱|檔名|名稱|名字)"
        ))
        .is_some()
    {
        return Some(Meaning::Nothing);
    }
    if let Some(action) = take_place(phrase, true) {
        return Some(one(action));
    }
    let side = re!(concat!(
        "(",
        word!(),
        ")(?:以|之|的)?(前|後)(?:面|方)?的?(?:所有|全部)?(?:文字|內容|字|部分|東西)?"
    ));
    if let Some(found) = phrase.take(side) {
        return Some(one(Action::Cut {
            marker: phrase.literal(group(&found, 1)?),
            after: group(&found, 2) == Some("前"),
            include_marker: true,
            case_sensitive: false,
        }));
    }
    let without = |pattern: &str| Action::Regex {
        pattern: pattern.into(),
        replacement: String::new(),
        case_sensitive: true,
        first_only: false,
    };
    if phrase.take(re!("數字")).is_some() {
        return Some(one(without(r"\D+")));
    }
    if phrase.take(re!("中文字?")).is_some() {
        return Some(one(without(r"[^\p{Han}]+")));
    }
    Some(Meaning::Unknown)
}

const COPY: usize = 0;
const SHORTCUT: usize = 1;
const URLS: usize = 2;
const SPACES: usize = 3;
const REPEATED: usize = 4;

fn cleanup(what: usize) -> Rule {
    Rule::new(Action::Cleanup {
        trim: what == SPACES,
        collapse_spaces: what == SPACES,
        remove_copy_suffix: what == COPY,
        remove_shortcut_suffix: what == SHORTCUT,
        remove_urls: what == URLS,
        collapse_separators: what == REPEATED,
    })
}

fn without_spaces() -> Rule {
    Rule::new(Action::Separators {
        space: true,
        underscore: false,
        hyphen: false,
        dot: false,
        to: String::new(),
    })
}

fn removal(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    // "Do not fill with zeros" removes nothing.
    let refusals = re!("不要(?:補|加|分隔|改|動|變|底線|連字號)");
    if !re!(remove!()).is_match(&refusals.replace_all(&phrase.text, "")) {
        return None;
    }
    // "Delete A and put B there" is a replacement.
    if phrase.has(re!("取代|代替")) {
        return None;
    }
    phrase.drop(re!(concat!(remove!(), "掉?")));
    let mut rules: Vec<Rule> = Vec::new();
    let mut choice: Option<(Question, Vec<Vec<Rule>>)> = None;

    // "Remove (2)" means this very text.
    while let Some(found) = phrase.take(re!(r"[(（\[]\s*[A-Za-z0-9 _-]+\s*[)）\]]")) {
        let text = group(&found, 0)?.to_string();
        rules.push(Rule::new(Action::RemoveText {
            text,
            case_sensitive: false,
        }));
    }
    brackets(phrase, &mut rules, &mut choice);
    for (pattern, what) in [
        (
            re!("(?i)(?:複製|副本|拷貝|copy)的?(?:標記|字樣|字尾|後綴|記號|文字)?"),
            COPY,
        ),
        (re!("捷徑的?(?:標記|字樣|字尾|後綴|記號|文字)?"), SHORTCUT),
        (re!("(?i)(?:網址|網站|網域|連結|url)(?:文字)?"), URLS),
        (
            re!("(?:多餘|重複|連續|多的|首尾|前後|頭尾)的?(?:空白字元|空白|空格)"),
            SPACES,
        ),
        (
            re!("(?:多餘|重複|連續)的?(?:分隔符號|符號|底線|連字號|標點符號|標點)"),
            REPEATED,
        ),
    ] {
        if phrase.take(pattern).is_some() {
            rules.push(cleanup(what));
        }
    }
    if phrase
        .take(re!("(?:所有|全部)的?(?:空白字元|空白|空格)"))
        .is_some()
    {
        rules.push(without_spaces());
    } else if phrase.take(re!("空白字元|空白|空格")).is_some() {
        offer(
            &mut choice,
            Question::WhichSpaces,
            vec![vec![cleanup(SPACES)], vec![without_spaces()]],
        );
    }
    if let Some(action) = take_place(phrase, false) {
        rules.push(Rule::new(action));
    }
    digits(phrase, &mut rules, &mut choice);
    marked_places(phrase, &mut rules);
    let letters = |pattern: &str| {
        Rule::new(Action::Regex {
            pattern: pattern.into(),
            replacement: String::new(),
            case_sensitive: true,
            first_only: false,
        })
    };
    for (pattern, what) in [
        (re!("(?i)表情符號|表情|emoji"), EMOJI),
        (re!("英文字母|英文字?|字母"), "[A-Za-z]+"),
        (re!("中文字?|國字"), r"\p{Han}+"),
    ] {
        if phrase.take(pattern).is_some() {
            rules.push(letters(what));
        }
    }
    for (pattern, at) in [
        (re!("底線"), 1),
        (re!("連字號|減號|橫線|破折號"), 2),
        (re!("句點|小數點"), 3),
    ] {
        if phrase.take(pattern).is_some() {
            rules.push(Rule::new(Action::Separators {
                space: false,
                underscore: at == 1,
                hyphen: at == 2,
                dot: at == 3,
                to: String::new(),
            }));
        }
    }
    while let Some(found) = phrase.take(re!(word!())) {
        let text = phrase.literal(group(&found, 0)?);
        rules.push(Rule::new(Action::RemoveText {
            text,
            case_sensitive: false,
        }));
    }
    if rules.is_empty() && choice.is_none() {
        return Some(unquoted(phrase, |text| {
            vec![vec![Rule::new(Action::RemoveText {
                text: text.to_string(),
                case_sensitive: false,
            })]]
        }));
    }
    Some(match choice {
        None => Meaning::Rules(rules),
        Some((question, options)) => Meaning::Choice(
            question,
            options
                .into_iter()
                .map(|option| rules.iter().cloned().chain(option).collect())
                .collect(),
        ),
    })
}

/// Pictures among the letters, with what joins and colours them.
const EMOJI: &str =
    r"[\p{Extended_Pictographic}\x{FE0F}\x{200D}\x{1F3FB}-\x{1F3FF}\x{1F1E6}-\x{1F1FF}]+";

/// Adds a question. Two at once are asked as every combination of answers.
fn offer(
    choice: &mut Option<(Question, Vec<Vec<Rule>>)>,
    question: Question,
    options: Vec<Vec<Rule>>,
) {
    *choice = Some(match choice.take() {
        None => (question, options),
        Some((first, before)) => {
            let combined = before
                .iter()
                .flat_map(|a| options.iter().map(|b| a.iter().chain(b).cloned().collect()))
                .collect();
            (first, combined)
        }
    });
}

/// Asks whether words without quotation marks are the text meant.
fn unquoted(phrase: &mut Phrase<'_>, rules: impl Fn(&str) -> Vec<Vec<Rule>>) -> Meaning {
    let rest = phrase.rest();
    if rest.is_empty() || rest.contains(' ') || rest.chars().count() > 20 {
        return Meaning::Unknown;
    }
    phrase.text.clear();
    Meaning::Choice(Question::ThisText, rules(&rest))
}

fn brackets(
    phrase: &mut Phrase<'_>,
    rules: &mut Vec<Rule>,
    choice: &mut Option<(Question, Vec<Vec<Rule>>)>,
) {
    let mut kinds = [false; 4];
    for (at, pattern) in [
        re!("圓括號|小括號|圓括弧|小括弧"),
        re!("方括號|中括號|方括弧|中括弧|方頭括號"),
        re!("大括號|花括號|大括弧|花括弧"),
        re!("書名號|直角引號|引號"),
    ]
    .into_iter()
    .enumerate()
    {
        kinds[at] = phrase.drop(pattern);
    }
    let every = phrase
        .take(re!("(?:所有|全部|各種|任何)的?(?:括號|括弧)"))
        .is_some();
    let plain = phrase.drop(re!("括號|括弧")) && !kinds.contains(&true) && !every;
    if every {
        kinds = [true; 4];
    }
    if !plain && !kinds.contains(&true) {
        return;
    }
    let kept = phrase
        .take(re!(
            "(?:但是|但)?(?:要|只|會)?(?:保留|留下|不要動|不動)其?(?:裡面|裡|內|中間|中)?的?(?:文字|內容|字)?"
        ))
        .is_some()
        || phrase.take(re!("(?:符號)?本身|外框|的?符號")).is_some();
    let inside = phrase.drop(re!(
        "(?:以及|連同|包括|包含|及|和|與|跟|連)其?(?:文字|內容|字)|(?:以及|連同|包括|包含|還有|及|和|與|跟|連)?其?(?:裡面|裡頭|裡|內部|內|中間|中|其中)的?(?:所有|全部)?(?:文字|內容|字|東西|資料)?|內容|文字"
    ));
    let rule = |kinds: [bool; 4], keep_content| {
        Rule::new(Action::Brackets {
            round: kinds[0],
            square: kinds[1],
            curly: kinds[2],
            corner: kinds[3],
            keep_content,
        })
    };
    // "Brackets" alone are most often round ones, but who knows.
    let sets = if plain {
        vec![[true, false, false, false], [true; 4]]
    } else {
        vec![kinds]
    };
    let contents = match (kept, inside) {
        (true, _) => vec![true],
        (false, true) => vec![false],
        (false, false) => vec![false, true],
    };
    let mut options = Vec::new();
    for keep_content in contents {
        for set in &sets {
            options.push(vec![rule(*set, keep_content)]);
        }
    }
    if options.len() == 1 {
        rules.extend(options.remove(0));
    } else {
        offer(choice, Question::Brackets, options);
    }
}

fn digits(
    phrase: &mut Phrase<'_>,
    rules: &mut Vec<Rule>,
    choice: &mut Option<(Question, Vec<Vec<Rule>>)>,
) {
    let trim = |start, end| {
        Rule::new(Action::TrimDigits {
            start,
            end,
            separators: true,
        })
    };
    let all = Rule::new(Action::Regex {
        pattern: r"\d+".into(),
        replacement: String::new(),
        case_sensitive: true,
        first_only: false,
    });
    if phrase
        .take(re!(concat!(
            front!(),
            "(?:和|與|及|跟|、)",
            back!(),
            "的?(?:所有|全部)?的?(?:數字|",
            numbers!(),
            ")"
        )))
        .is_some()
    {
        rules.push(trim(true, true));
    }
    if phrase
        .take(re!(concat!(
            front!(),
            "的?(?:所有|全部)?的?(?:數字|",
            numbers!(),
            ")"
        )))
        .is_some()
    {
        rules.push(trim(true, false));
    }
    if phrase
        .take(re!(concat!(
            back!(),
            "的?(?:所有|全部)?的?(?:數字|",
            numbers!(),
            ")"
        )))
        .is_some()
    {
        rules.push(trim(false, true));
    }
    if phrase.take(re!("(?:所有|全部|任何)的?數字")).is_some() {
        rules.push(all);
    } else if phrase.take(re!(concat!("數字|", numbers!()))).is_some() {
        offer(
            choice,
            Question::WhichNumbers,
            vec![vec![trim(true, false)], vec![trim(false, true)], vec![all]],
        );
    }
}

/// Text before or after some other text, and text at one end only.
fn marked_places(phrase: &mut Phrase<'_>, rules: &mut Vec<Rule>) {
    let with = re!(concat!(
        "(",
        word!(),
        ")(?:以及|連同|包括|包含|及|和|與|跟)其?(?:以|之)?(前|後)(?:面|方)?的?(?:所有|全部)?的?(?:文字|內容|字|部分|東西)?"
    ));
    let without = re!(concat!(
        "(",
        word!(),
        ")(?:以|之|的)?(前|後)(?:面|方)?的?(?:所有|全部)?的?(?:文字|內容|字|部分|東西)"
    ));
    let bare = re!(concat!("(", word!(), ")(?:以|之)(前|後)"));
    for (pattern, include_marker) in [(with, true), (without, false), (bare, false)] {
        while let Some(found) = phrase.take(pattern) {
            let Some(marker) = group(&found, 1) else {
                break;
            };
            rules.push(Rule::new(Action::Cut {
                marker: phrase.literal(marker),
                after: group(&found, 2) == Some("後"),
                include_marker,
                case_sensitive: false,
            }));
        }
    }
    let prefix = re!(concat!(front!(), "的?(", word!(), ")"));
    let prefix_behind = re!(concat!("(", word!(), ")的?(?:前綴|字首|開頭)"));
    let suffix = re!(concat!(back!(), "的?(", word!(), ")"));
    let suffix_behind = re!(concat!("(", word!(), ")的?(?:後綴|字尾|結尾)"));
    for (pattern, at_start) in [
        (prefix, true),
        (prefix_behind, true),
        (suffix, false),
        (suffix_behind, false),
    ] {
        while let Some(found) = phrase.take(pattern) {
            let Some(text) = group(&found, 1).map(|w| phrase.literal(w)) else {
                break;
            };
            let (prefix, suffix) = if at_start {
                (text, String::new())
            } else {
                (String::new(), text)
            };
            rules.push(Rule::new(Action::RemoveAffix {
                prefix,
                suffix,
                case_sensitive: false,
            }));
        }
    }
}

/// Traditional and simplified characters, full and half width, Unicode forms.
fn script(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    let to_traditional = re!(concat!(
        "簡(?:體中文|體字|體|中)?(?:的)?(?:",
        into!(),
        "|轉換|轉|變|換|到|成)*(?:台灣|臺灣)?(?:繁體中文|繁體字|繁體|繁中|繁|正體)|(?:",
        into!(),
        "|轉換|轉|換|用)(?:台灣|臺灣)?(?:繁體中文|繁體字|繁體|繁中|正體)"
    ));
    let to_simplified = re!(concat!(
        "(?:繁|正)(?:體中文|體字|體|中)?(?:",
        into!(),
        "|轉換|轉|變|換|到|成)*簡(?:體中文|體字|體|中)?|(?:",
        into!(),
        "|轉換|轉|換|用)(?:簡體中文|簡體字|簡體|簡中)"
    ));
    if phrase.take(to_simplified).is_some() {
        return Some(one(Action::Chinese {
            to: ChineseVariant::Simplified,
        }));
    }
    if phrase.take(to_traditional).is_some() {
        let phrases = phrase.drop(re!(
            "(?:使用|用|改用|換成)?(?:台灣|臺灣)?的?(?:慣用語|用語|用詞|慣用詞)"
        ));
        return Some(one(Action::Chinese {
            to: if phrases {
                ChineseVariant::TaiwanPhrases
            } else {
                ChineseVariant::Taiwan
            },
        }));
    }
    let width = re!(concat!(
        "(?:",
        into!(),
        "|轉換|轉|換|用)(半形|全形)(?:字元|字)?"
    ));
    if let Some(found) = phrase.take(width) {
        phrase.drop(re!("(?:半形|全形)(?:字元|字)?"));
        // Only some kinds of letters, if any are named.
        let named = WidthOptions {
            alphanumeric: phrase.drop(re!("英文數字|英數字?|英文字母|英文|字母|數字")),
            symbols: phrase.drop(re!("標點符號|標點|符號")),
            space: phrase.drop(re!("空白字元|空白|空格")),
            katakana: false,
        };
        let any = named.alphanumeric || named.symbols || named.space;
        return Some(one(Action::Width {
            to_full: group(&found, 1) == Some("全形"),
            options: if any { named } else { WidthOptions::default() },
        }));
    }
    if phrase
        .take(re!(
            "(?i)(?:unicode|字元)?的?(?:正規化|標準化|正常化)|nfk?c"
        ))
        .is_some()
    {
        let compatible = phrase.whole.to_ascii_lowercase().contains("nfkc");
        phrase.drop(re!("(?i)nfk?c|unicode"));
        return Some(one(Action::Normalize {
            form: if compatible {
                NormalForm::Nfkc
            } else {
                NormalForm::Nfc
            },
        }));
    }
    None
}

fn letters(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    let case = |mode| Rule::new(Action::Case { mode });
    if phrase.has(re!("大小寫")) {
        phrase.drop(re!("大小寫"));
        if phrase.take(re!("互換|對調|顛倒|反轉|交換")).is_some() {
            return Some(Meaning::Rules(vec![case(CaseMode::Swap)]));
        }
        phrase.drop(re!("一致|統一|轉換"));
        return Some(Meaning::Choice(
            Question::WhichCase,
            vec![
                vec![case(CaseMode::Lower)],
                vec![case(CaseMode::Upper)],
                vec![case(CaseMode::Title)],
            ],
        ));
    }
    let first = re!(
        "(每個|各個|所有)?(?:英文)?(單字|字|詞)?的?(?:第一個字母|首字母|首字|字首|開頭字母)的?"
    );
    if phrase.has(re!("大寫")) && phrase.has(first) {
        let found = phrase.take(first)?;
        phrase.take(re!(concat!("(?:", into!(), "|轉|用)?大寫")));
        if group(&found, 1).is_some() || group(&found, 2) == Some("單字") {
            return Some(Meaning::Rules(vec![case(CaseMode::Title)]));
        }
        return Some(Meaning::Choice(
            Question::WhichCase,
            vec![vec![case(CaseMode::Title)], vec![case(CaseMode::Sentence)]],
        ));
    }
    for (pattern, mode) in [
        (
            re!(concat!(
                "(?:大寫)?(?:",
                into!(),
                "|轉換|轉|換|用|全部|全)?小寫"
            )),
            CaseMode::Lower,
        ),
        (
            re!(concat!(
                "(?:小寫)?(?:",
                into!(),
                "|轉換|轉|換|用|全部|全)?大寫"
            )),
            CaseMode::Upper,
        ),
    ] {
        if phrase.take(pattern).is_some() {
            return Some(Meaning::Rules(vec![case(mode)]));
        }
    }
    None
}

/// Fills numbers that are in the names already.
fn padding(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    if phrase.has(re!("流水號|編號|從.*開始"))
        || !phrase.has(re!("補零|補0|補足|補到|補成|補滿|補齊"))
    {
        return None;
    }
    phrase.drop(re!("前面|前方|不足的?|數字|集數|話數|頁數|號碼"));
    let width = phrase.take(re!(concat!(count!(), "\\s*(?:位數|位|碼)")));
    phrase.drop(re!("補零|補0|補足|補到|補成|補滿|補齊"));
    let pad = |width| {
        vec![Rule::new(Action::PadNumbers {
            width,
            occurrence: Occurrence::All,
        })]
    };
    Some(match width.and_then(|w| group_number(&w, 1)) {
        Some(width) if (1..=20).contains(&width) => Meaning::Rules(pad(width)),
        Some(_) => Meaning::Unknown,
        None => Meaning::Choice(Question::HowManyDigits, vec![pad(2), pad(3), pad(4)]),
    })
}

fn take_order(phrase: &mut Phrase<'_>) -> Option<Numbering> {
    let found = phrase.take(re!(
        "(?:依照|依據|根據|按照|依|按|照)?(拍攝|拍照|建立|創建|修改|更新|檔案名稱|檔名|名稱|名字|日期|時間|清單|目前)的?(?:日期|時間|先後)?(?:的|以)?(?:[由從](?:舊到新|小到大|(新到舊|大到小)))?的?(?:排序|排列|順序|先後順序|先後|次序)(?:來|去)?"
    ))?;
    Some(Numbering {
        order: order_named(group(&found, 1)?),
        descending: take_direction(phrase) || group(&found, 2).is_some(),
        ..Numbering::default()
    })
}

fn order_named(word: &str) -> NumberOrder {
    match word {
        "拍攝" | "拍照" | "日期" | "時間" => NumberOrder::Taken,
        "建立" | "創建" => NumberOrder::Created,
        "修改" | "更新" => NumberOrder::Modified,
        "清單" | "目前" => NumberOrder::List,
        _ => NumberOrder::Name,
    }
}

/// "Number them by date": beside a number, that is an order as well.
fn take_basis(phrase: &mut Phrase<'_>) -> Option<Numbering> {
    let found = phrase.take(re!(
        "(?:依照|依據|根據|按照|依|按|照)(拍攝|拍照|建立|創建|修改|更新|檔案名稱|檔名|名稱|名字|日期|時間)的?(?:日期|時間)?(?:的?先後)?(?:來|去)?"
    ))?;
    Some(Numbering {
        order: order_named(group(&found, 1)?),
        ..Numbering::default()
    })
}

/// Whether to count from the last one.
fn take_direction(phrase: &mut Phrase<'_>) -> bool {
    phrase.drop(re!("由舊到新|從舊到新|由小到大|從小到大|升序|正序"));
    phrase
        .take(re!(
            "由新到舊|從新到舊|由大到小|從大到小|倒序|反序|反向|遞減|降序|倒過來"
        ))
        .is_some()
}

/// How the parts of a name are to be joined, if it says so.
fn take_joint(phrase: &mut Phrase<'_>) -> Option<String> {
    if phrase
        .take(re!(
            "(?:不要|不用|不加|沒有|無)(?:加)?(?:分隔符號|分隔|底線|連字號)"
        ))
        .is_some()
    {
        return Some(String::new());
    }
    let found = phrase.take(re!(concat!(
        "(?:中間|之間)?(?:用|以|使用|加上|加)\\s*(底線|連字號|減號|橫線|空格|空白|句點|",
        word!(),
        ")\\s*(?:符號)?(?:來)?(?:隔開|分隔|分開|連接|區隔|相連)"
    )))?;
    Some(match group(&found, 1)? {
        "底線" => "_".into(),
        "連字號" | "減號" | "橫線" => "-".into(),
        "空格" | "空白" => " ".into(),
        "句點" => ".".into(),
        word => phrase.literal(word),
    })
}

fn take_side(phrase: &mut Phrase<'_>) -> Option<Position> {
    let at_front = re!(concat!("(?:", add!(), "|到)?(?:在|檔名|的)*", front!()));
    if phrase.take(at_front).is_some() {
        return Some(Position::Start);
    }
    let at_back = re!(concat!("(?:", add!(), "|到)?(?:在|檔名|的)*", back!()));
    phrase.take(at_back).map(|_| Position::End)
}

/// What is said about how to count.
struct Counting {
    numbering: Numbering,
    per_folder: bool,
    start: Option<i64>,
    step: i64,
    width: Option<usize>,
}

fn counts_from() -> &'static Regex {
    re!("(?:從|由|自)?\\s*([0-9]+|[一二兩三四五六七八九十]+)\\s*號?(?:開始|起算|起)")
}

fn take_counting(phrase: &mut Phrase<'_>) -> Counting {
    let existing = if phrase
        .take(re!("(?:填補|補上|補齊|補足|補|填)(?:上|滿)?(?:缺少|缺漏|中間)?的?(?:缺號|空號|缺少|缺漏|空缺|缺)(?:的?(?:流水號|編號|號碼))?"))
        .is_some()
    {
        Existing::FillGaps
    } else if phrase
        .take(re!("(?:接續|延續|接在|繼續|沿用|承接)(?:著)?(?:既有|現有|原有|已有|之前|目前)?的?(?:最大)?的?(?:流水號|編號|號碼)?(?:之後|後面|後)?"))
        .is_some()
    {
        Existing::Continue
    } else {
        Existing::Ignore
    };
    let mut numbering = take_order(phrase)
        .or_else(|| take_basis(phrase))
        .unwrap_or_default();
    numbering.existing = existing;
    numbering.descending |= take_direction(phrase);
    let per_folder = phrase
        .take(re!(
            "(?:每個|各個|各|依|按|不同)資料夾(?:都|分別|各自|內|裡)*(?:重新|分開|分別|各自|獨立)?(?:計算)?"
        ))
        .is_some();
    let step = phrase
        .take(re!(concat!(
            "(?:間隔|每次加|每次增加|每次遞增|每次跳|遞增|相隔)(?:為|是)?\\s*",
            count!()
        )))
        .and_then(|g| group_number(&g, 1))
        .and_then(|step| i64::try_from(step).ok())
        .unwrap_or(1);
    let digits = if phrase.take(re!("(?:不要|不用|不)補零")).is_some() {
        Some(1)
    } else {
        phrase
            .take(re!(concat!(
                "(?:補足|補到|補成|補滿|固定|總共|共)?",
                count!(),
                "\\s*(?:位數|位|碼)的?(?:數字)?"
            )))
            .and_then(|g| group_number(&g, 1))
    };
    let start = phrase
        .take(counts_from())
        .or_else(|| {
            phrase.take(re!(
                "(?:從|由|自)\\s*([0-9]+|[一二兩三四五六七八九十]+)\\s*號?(?:重新|依序)?(?:編號|編|計算|算|數)"
            ))
        })
        .or_else(|| {
            phrase.take(re!(
                "(?:起始值?|起始號碼?|開始號碼)(?:為|是|設為)?\\s*([0-9]+)"
            ))
        })
        .or_else(|| phrase.take(re!(concat!("(?:", numbers!(), ")\\s*([0-9]+)"))))
        .and_then(|g| group(&g, 1).map(str::to_string));
    // 001 says how many digits there are.
    let written = start
        .as_deref()
        .filter(|s| s.starts_with('0') && s.len() > 1)
        .map(str::len);
    phrase.drop(re!("補零|補0"));
    Counting {
        numbering,
        per_folder,
        start: start
            .as_deref()
            .and_then(number)
            .and_then(|n| i64::try_from(n).ok()),
        step,
        width: digits.or(written),
    }
}

fn numbering(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    let named = phrase.has(re!(numbers!()));
    if !named && !(phrase.has(counts_from()) && !phrase.has(re!("第"))) {
        return None;
    }
    let letters = phrase
        .take(re!("(?i)(?:英文字母|字母|英文|abc)(?:流水號|編號|序號)?"))
        .is_some();
    let Counting {
        numbering,
        per_folder,
        start,
        step,
        width,
    } = take_counting(phrase);
    let separator = take_joint(phrase);
    let side = take_side(phrase);
    phrase.drop(re!(concat!(
        "(?:重新|依序|按順序|自動|順序|連續|數字)*",
        numbers!(),
        "|重新|依序|順序|開始"
    )));
    phrase.drop(re!(add!()));
    let start = start.unwrap_or(1);
    let padding = width.unwrap_or(3);
    if !(1..=20).contains(&padding) || step == 0 {
        return Some(Meaning::Unknown);
    }
    let position = side.unwrap_or(Position::End);
    let separator = separator.unwrap_or_else(|| "_".into());
    if letters {
        let counter = Block::Counter(Counter {
            style: crate::template::CounterStyle::Upper,
            per_folder,
            width: 1,
            start: start.max(1),
            step,
        });
        let joint = Block::Text(separator);
        let blocks = if position == Position::Start {
            [counter, joint, Block::Name]
        } else {
            [Block::Name, joint, counter]
        };
        return Some(one(Action::Template {
            template: template_source(&blocks),
            numbering,
        }));
    }
    Some(one(Action::Number {
        start,
        step,
        padding,
        separator,
        position,
        per_folder,
        numbering,
    }))
}

fn date(phrase: &mut Phrase<'_>, today: &str) -> Option<Meaning> {
    let word = re!("(拍攝|拍照|建立|創建|修改|更新|今天|今日|當天|當日)?的?(日期|時間|年月日)");
    if !phrase.has(word) || !phrase.has(re!(concat!(add!(), "|", front!(), "|", back!()))) {
        return None;
    }
    let found = phrase.take(word)?;
    let format = if phrase
        .take(re!("(?i)(?:格式)?(?:為|是|用)?\\s*(?:年-月-日|yyyy-mm-dd|[0-9]{4}-[0-9]{2}-[0-9]{2})(?:格式)?"))
        .is_some()
    {
        "%Y-%m-%d"
    } else if group(&found, 2) == Some("時間") {
        "%Y%m%d_%H%M%S"
    } else {
        "%Y%m%d"
    };
    let joint = take_joint(phrase).unwrap_or_else(|| "_".into());
    let position = take_side(phrase).unwrap_or(Position::Start);
    phrase.drop(re!(add!()));
    let rule = |value: Block| {
        let joint = Block::Text(joint.clone());
        let blocks = if position == Position::Start {
            [value, joint]
        } else {
            [joint, value]
        };
        vec![Rule::new(Action::AddText {
            text: template_source(&blocks),
            position,
        })]
    };
    let of = |source| rule(Block::Date(source, format.into()));
    Some(match group(&found, 1) {
        Some("拍攝" | "拍照") => Meaning::Rules(of(DateSource::Taken)),
        Some("建立" | "創建") => Meaning::Rules(of(DateSource::Created)),
        Some("修改" | "更新") => Meaning::Rules(of(DateSource::Modified)),
        Some(_) => Meaning::Rules(rule(Block::Text(today.to_string()))),
        None => Meaning::Choice(
            Question::WhichDate,
            vec![
                of(DateSource::Taken),
                of(DateSource::Modified),
                of(DateSource::Created),
            ],
        ),
    })
}

const SPACE: usize = 0;
const UNDERSCORE: usize = 1;
const HYPHEN: usize = 2;
const DOT: usize = 3;

/// The separators named in some words, if nothing else is.
fn named_separators(words: &str) -> Option<[bool; 4]> {
    let mut found = [false; 4];
    let mut rest = words.to_string();
    for (names, which) in [
        (
            &["分隔符號", "分隔字元", "分隔"][..],
            vec![SPACE, UNDERSCORE, HYPHEN],
        ),
        (&["空白字元", "空白", "空格"], vec![SPACE]),
        (&["底線"], vec![UNDERSCORE]),
        (&["連字號", "減號", "橫線", "破折號"], vec![HYPHEN]),
        (&["句點", "小數點", "點"], vec![DOT]),
    ] {
        for name in names {
            if rest.contains(name) {
                rest = rest.replace(name, "");
                which.iter().for_each(|&w| found[w] = true);
            }
        }
    }
    let rest =
        re!("把|將|請|所有|全部|每個|的|和|與|及|跟|或|都|統一|檔名|名稱|裡面|裡|中|、|､|\\s")
            .replace_all(&rest, "");
    (rest.is_empty() && found.contains(&true)).then_some(found)
}

fn replacing(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    let swapped = re!("用(.+?)(?:來)?(?:取代|代替|替換|換掉)(?:掉)?(.+)$");
    let usual = re!(concat!(
        "^(.+?)\\s*(?:",
        into!(),
        "|(?:全部|都)*(?:取代|替換|換)(?:成|為)?)\\s*(.+)$"
    ));
    let text = phrase.text.clone();
    let (from, to) = if let Some(found) = swapped.captures(&text) {
        (found.get(2)?.as_str(), found.get(1)?.as_str())
    } else {
        let found = usual.captures(&text)?;
        (found.get(1)?.as_str(), found.get(2)?.as_str())
    };
    if let Some(chosen) = named_separators(from) {
        let to = match named_separators(to) {
            Some([true, false, false, false]) => Some(" ".to_string()),
            Some([false, true, false, false]) => Some("_".to_string()),
            Some([false, false, true, false]) => Some("-".to_string()),
            Some([false, false, false, true]) => Some(".".to_string()),
            _ => re!(concat!("^\\s*(", quote!(), "|[_ .-])$"))
                .captures(to)
                .and_then(|c| c.get(1))
                .map(|c| phrase.literal(c.as_str())),
        }?;
        phrase.text.clear();
        return Some(one(Action::Separators {
            space: chosen[SPACE],
            underscore: chosen[UNDERSCORE],
            hyphen: chosen[HYPHEN],
            dot: chosen[DOT],
            to,
        }));
    }
    let words =
        re!("把|將|請|所有|全部|每個|檔名|名稱|裡面|裡|中|的|文字|字樣|幫我|第一個|最後一個|\\s");
    let occurrence = if from.contains("第一個") {
        Occurrence::First
    } else if from.contains("最後一個") {
        Occurrence::Last
    } else {
        Occurrence::All
    };
    // What is meant, and whether it was in quotation marks or plainly a word.
    let term = |text: &str| -> Option<(String, bool)> {
        let bare = words.replace_all(text, "").into_owned();
        let sure = re!(concat!("^", word!(), "$")).is_match(&bare);
        let separator = match named_separators(&bare) {
            Some([true, false, false, false]) => Some(" "),
            Some([false, true, false, false]) => Some("_"),
            Some([false, false, true, false]) => Some("-"),
            Some([false, false, false, true]) => Some("."),
            _ => None,
        };
        if let Some(separator) = separator {
            return Some((separator.to_string(), true));
        }
        let quotes = bare.chars().filter(|c| phrase.quoted(*c).is_some()).count();
        // A quoted text with other words around it is not understood.
        let mixed = quotes > 0 && !sure;
        (!bare.is_empty() && !mixed && bare.chars().count() <= 20)
            .then(|| (phrase.literal(&bare), sure))
    };
    let ((find, sure), (replace, also)) = (term(from)?, term(to)?);
    let rule = Rule::new(Action::Replace {
        find,
        replace,
        case_sensitive: false,
        occurrence,
    });
    phrase.text.clear();
    Some(if sure && also {
        Meaning::Rules(vec![rule])
    } else {
        Meaning::Choice(Question::ThisText, vec![vec![rule]])
    })
}

fn adding(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    if !phrase.has(re!(add!())) {
        return None;
    }
    let beside = re!(concat!(
        "在?\\s*(",
        word!(),
        ")\\s*的?(之前|之後|前面|後面|前方|後方|前|後)的?\\s*",
        add!(),
        "\\s*(",
        word!(),
        ")"
    ));
    if let Some(found) = phrase.take(beside) {
        let find = phrase.literal(group(&found, 1)?);
        let text = phrase.literal(group(&found, 3)?);
        let before = group(&found, 2)?.contains('前');
        let replace = if before {
            format!("{text}{find}")
        } else {
            format!("{find}{text}")
        };
        return Some(one(Action::Replace {
            find,
            replace,
            case_sensitive: true,
            occurrence: Occurrence::All,
        }));
    }
    let at = phrase.take(re!(concat!(
        "在?第",
        count!(),
        characters!(),
        "的?(之前|之後|前面|後面|前方|後方|前|後)"
    )));
    let side = match &at {
        Some(found) => {
            let count = group_number(found, 1)?;
            let before = group(found, 2)?.contains('前');
            Some(Position::FromStart(count.saturating_sub(before.into())))
        }
        // "In front of the extension" is the end of the name.
        None if phrase
            .take(re!("在?副檔名的?(?:之前|前面|前方|前)"))
            .is_some() =>
        {
            Some(Position::End)
        }
        None => take_side(phrase),
    };
    phrase.drop(re!(add!()));
    let joint = take_joint(phrase);
    // The value, and whether it needs something between it and the name.
    let (value, live, sure) = if phrase
        .take(re!("(?:上一層|上層)資料夾的?(?:名稱|名字|名)?"))
        .is_some()
    {
        ("{parent:2}".to_string(), true, true)
    } else if phrase.take(re!("資料夾的?(?:名稱|名字|名)?")).is_some() {
        ("{parent}".to_string(), true, true)
    } else if let Some(found) = phrase.take(re!(word!())) {
        (plain(&phrase.literal(group(&found, 0)?)), false, true)
    } else if let Some(found) = phrase.take(re!("底線|連字號|減號|空格")) {
        let text = match group(&found, 0)? {
            "底線" => "_",
            "空格" => " ",
            _ => "-",
        };
        (text.to_string(), false, true)
    } else {
        let rest = phrase.rest();
        if rest.is_empty() || rest.contains(' ') || rest.chars().count() > 20 {
            return Some(Meaning::Unknown);
        }
        phrase.text.clear();
        (plain(&rest), false, false)
    };
    let joint = joint.unwrap_or_else(|| if live { "_".into() } else { String::new() });
    let rule = |position| {
        let text = if position == Position::Start {
            format!("{value}{}", plain(&joint))
        } else {
            format!("{}{value}", plain(&joint))
        };
        vec![Rule::new(Action::AddText { text, position })]
    };
    Some(match side {
        None => Meaning::Choice(
            Question::Where,
            vec![rule(Position::Start), rule(Position::End)],
        ),
        Some(position) if sure => Meaning::Rules(rule(position)),
        Some(position) => Meaning::Choice(Question::ThisText, vec![rule(position)]),
    })
}

fn tidying(phrase: &mut Phrase<'_>) -> Option<Meaning> {
    phrase.take(re!("整理|合併|縮減|壓縮|修剪|統一")).as_ref()?;
    phrase.drop(re!("多餘|重複|連續|首尾|前後"));
    let spaces = phrase.take(re!("空白字元|空白|空格")).is_some();
    let marks = phrase
        .take(re!("分隔符號|底線|連字號|標點符號|標點"))
        .is_some();
    let mut rules = Vec::new();
    if spaces {
        rules.push(cleanup(SPACES));
    }
    if marks {
        rules.push(cleanup(REPEATED));
    }
    Some(if rules.is_empty() {
        Meaning::Unknown
    } else {
        Meaning::Rules(rules)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Metadata, NameInput, Pipeline};

    fn read(text: &str) -> Vec<Clause> {
        read_command(text, "20261226")
    }

    /// What a fully understood instruction makes of a name, the third of its
    /// list.
    fn run(text: &str, name: &str) -> String {
        let clauses = read(text);
        assert!(!clauses.is_empty(), "{text}");
        let mut rules = Vec::new();
        for clause in clauses {
            assert!(clause.is_clear(), "{text}: {clause:?}");
            if let Meaning::Rules(more) = clause.meaning {
                rules.extend(more);
            }
        }
        apply(rules, name, text)
    }

    fn apply(rules: Vec<Rule>, name: &str, text: &str) -> String {
        let meta = Metadata {
            modified: jiff::civil::DateTime::new(2026, 12, 24, 8, 5, 0, 0).ok(),
            created: jiff::civil::DateTime::new(2026, 12, 23, 8, 5, 0, 0).ok(),
            ..Metadata::default()
        };
        let input = NameInput {
            name,
            is_dir: false,
            parents: &["台南".to_string(), "2026".to_string()],
            folder: 0,
            meta: &meta,
        };
        Pipeline::compile(&arrange(rules))
            .unwrap_or_else(|e| panic!("{text}: {e:?}"))
            .apply(&input, 2)
            .unwrap()
    }

    /// The question asked and the result of each answer.
    fn ask(text: &str, name: &str) -> (Question, Vec<String>) {
        let clauses = read(text);
        assert_eq!(clauses.len(), 1, "{text}: {clauses:?}");
        let clause = clauses.into_iter().next().unwrap();
        assert_eq!(clause.left_over, None, "{text}");
        match clause.meaning {
            Meaning::Choice(question, options) => (
                question,
                options.into_iter().map(|o| apply(o, name, text)).collect(),
            ),
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn the_sentence_from_the_specification() {
        let text = "把所有方括號及裡面的文字刪掉，從 001 開始編號，副檔名改成小寫。";
        let clauses = read(text);
        assert_eq!(clauses.len(), 3);
        assert!(clauses.iter().all(Clause::is_clear), "{clauses:?}");
        assert!(matches!(
            &clauses[0].meaning,
            Meaning::Rules(r) if matches!(r[0].action,
                Action::Brackets { square: true, round: false, keep_content: false, .. })
        ));
        assert!(matches!(
            &clauses[1].meaning,
            Meaning::Rules(r) if matches!(r[0].action,
                Action::Number { start: 1, step: 1, padding: 3, .. })
        ));
        assert_eq!(run(text, "[字幕組] 散步【完】.MP4"), "散步_003.mp4");
    }

    #[test]
    fn a_number_after_added_text_is_a_step_of_its_own() {
        for (text, expected) in [
            (
                "在開頭加上「台南旅行_」，從 001 開始編號",
                "台南旅行_甲_003.txt",
            ),
            (
                "在開頭加上「台南旅行_」，從 5 開始編號，三位數，放在最前面",
                "007_台南旅行_甲.txt",
            ),
            (
                "在開頭加上修改日期，用底線分隔，從 001 開始編號",
                "20261224_甲_003.txt",
            ),
            ("把「甲」改成「乙」，從 11 開始編號，間隔 2", "乙_015.txt"),
            // Here it does say more about the number before it.
            ("加上流水號，從 5 開始編號，補到四位數", "甲_0007.txt"),
            ("依修改日期排序編號，從 001 開始", "甲_003.txt"),
        ] {
            assert_eq!(run(text, "甲.txt"), expected, "{text}");
        }
    }

    #[test]
    fn everyday_wording() {
        for (text, name, expected) in [
            ("移除檔名中的 (2)", "甲 (2)2.txt", "甲 2.txt"),
            ("把第 5 個字後面的都刪掉", "abcdefg.txt", "abcde.txt"),
            ("刪除第3個字之前的文字", "abcdefg.txt", "cdefg.txt"),
            ("刪除第 2 個字後面的 3 個字", "abcdefg.txt", "abfg.txt"),
            ("只保留第4個字後面的文字", "abcdefg.txt", "efg.txt"),
            ("只保留第 4 個字前面的內容", "abcdefg.txt", "abc.txt"),
            ("每個資料夾重新從 1 編號", "甲.txt", "甲_003.txt"),
            (
                "把所有檔案依照修改日期重新編號，從 0001 開始",
                "甲.txt",
                "甲_0003.txt",
            ),
            (
                "全部重新命名為「台南旅行_」加三位數編號",
                "甲.txt",
                "台南旅行_003.txt",
            ),
            ("用修改日期加底線加原檔名命名", "甲.txt", "20261224_甲.txt"),
            (
                "以資料夾名稱加流水號重新命名，用減號分隔",
                "甲.txt",
                "台南-003.txt",
            ),
        ] {
            assert_eq!(run(text, name), expected, "{text}");
        }
        for (text, name, expected) in [
            ("在副檔名前面加上「_v2」", "甲.txt", "甲_v2.txt"),
            ("每張照片用修改時間命名", "甲.txt", "20261224_080500.txt"),
            (
                "請依照修改日期從新到舊排序，然後用「會議」加編號命名",
                "甲.txt",
                "會議_003.txt",
            ),
            ("全形英數轉半形", "ＡＢ１　（甲）.txt", "AB1　（甲）.txt"),
            ("把全形的標點符號改成半形", "Ａ（甲）.txt", "Ａ(甲).txt"),
        ] {
            assert_eq!(run(text, name), expected, "{text}");
        }
        for text in [
            "把半形括號改成全形",
            "把檔名中的日期移到最前面",
            "只處理 jpg 檔",
            "幫我整理一下",
            "把檔案依序重新命名",
        ] {
            assert!(!read(text)[0].is_clear(), "{text}");
        }
        let (question, results) = ask("檔名改成 台南旅行_001 這種格式", "甲.txt");
        assert_eq!(question, Question::ThisText);
        assert_eq!(results, ["台南旅行_003.txt"]);
        // It is not certain whether the fifth letter goes as well.
        assert!(!read("把第 5 個字以後刪掉")[0].is_clear());
        let ordered = read("依拍攝日期編號，由新到舊");
        assert!(matches!(
            &ordered[0].meaning,
            Meaning::Rules(r) if matches!(r[0].action, Action::Number { numbering: Numbering {
                order: NumberOrder::Taken, descending: true, .. }, .. })
        ));
    }

    #[test]
    fn removing() {
        for (text, name, expected) in [
            ("移除「IMG_」", "IMG_01.jpg", "01.jpg"),
            ("刪掉 IMG_ 和「_edit」", "IMG_01_edit.jpg", "01.jpg"),
            ("刪除前三個字", "甲乙丙丁.txt", "丁.txt"),
            ("把最後 2 個字刪掉", "甲乙丙丁.txt", "甲乙.txt"),
            ("刪除第2到第3個字", "甲乙丙丁.txt", "甲丁.txt"),
            ("去掉第十一個字", "abcdefghijklm.x", "abcdefghijlm.x"),
            ("刪除開頭的數字", "01_甲.txt", "甲.txt"),
            ("移除結尾的編號", "甲_12.txt", "甲.txt"),
            ("刪除所有數字", "a1b22c.txt", "abc.txt"),
            (
                "移除複製標記和網址",
                "www.example.com_歌 - 複製.mp3",
                "歌.mp3",
            ),
            ("去除多餘的空白", " a   b .txt", "a b.txt"),
            ("刪除所有空格", "a b c.txt", "abc.txt"),
            ("刪除「_」後面的文字", "甲_乙_丙.txt", "甲_.txt"),
            ("刪除「_」及後面的所有文字", "甲_乙_丙.txt", "甲.txt"),
            ("刪除「-」之前的內容", "甲-乙.txt", "-乙.txt"),
            ("移除開頭的「第」", "第第一.txt", "第一.txt"),
            ("移除圓括號但保留裡面的文字", "甲(乙).txt", "甲乙.txt"),
            (
                "請幫我把所有括號及內容都刪掉",
                "甲(乙)[丙]《丁》.txt",
                "甲.txt",
            ),
            ("移除【】和裡面的字", "【甲】乙.txt", "乙.txt"),
            ("刪除表情符號", "旅行😀👨‍👩‍👧.jpg", "旅行.jpg"),
            ("移除「把副檔名改成小寫」", "把副檔名改成小寫X.txt", "X.txt"),
            ("只保留前4個字", "20261226_甲.txt", "2026.txt"),
            ("只保留「_」後面的文字", "甲_乙.txt", "乙.txt"),
        ] {
            assert_eq!(run(text, name), expected, "{text}");
        }
    }

    #[test]
    fn changing() {
        for (text, name, expected) in [
            ("把「甲」改成「乙」", "甲1甲.txt", "乙1乙.txt"),
            ("將第一個「甲」換成「乙」", "甲1甲.txt", "乙1甲.txt"),
            ("用「B」取代「A」", "xAx.txt", "xBx.txt"),
            ("IMG 改成 Photo", "IMG_1.jpg", "Photo_1.jpg"),
            ("把底線改成空格", "a_b_c.txt", "a b c.txt"),
            ("空格和連字號都換成底線", "a b-c.txt", "a_b_c.txt"),
            ("分隔符號統一成底線", "a b-c_d.txt", "a_b_c_d.txt"),
            ("檔名改成小寫", "ABC.TXT", "abc.TXT"),
            ("英文轉大寫", "abc.txt", "ABC.txt"),
            ("每個單字的首字母大寫", "hello world.txt", "Hello World.txt"),
            ("檔名和副檔名都改成小寫", "ABC.TXT", "abc.txt"),
            ("全形轉半形", "ＡＢ１.txt", "AB1.txt"),
            ("簡體轉繁體", "会议记录.txt", "會議記錄.txt"),
            ("轉成繁體並使用台灣用語", "软件.txt", "軟體.txt"),
            ("副檔名統一格式", "a.JPEG", "a.jpg"),
            ("把副檔名改成 png", "a.jpg", "a.png"),
            ("把 .jpeg 改成 .jpg", "a.jpeg", "a.jpg"),
            ("把 .jpeg 改成 .jpg", "a.png", "a.png"),
            ("數字補零到三位數", "第7話.mkv", "第007話.mkv"),
            ("集數補足兩位", "第7話.mkv", "第07話.mkv"),
        ] {
            assert_eq!(run(text, name), expected, "{text}");
        }
    }

    #[test]
    fn adding_and_numbering() {
        for (text, name, expected) in [
            ("在前面加上「台南_」", "a.txt", "台南_a.txt"),
            ("檔名後面加入「(完)」", "a.txt", "a(完).txt"),
            ("在「甲」後面插入「乙」", "甲丙.txt", "甲乙丙.txt"),
            ("在第2個字後面插入「-」", "abcd.txt", "ab-cd.txt"),
            ("前面加上資料夾名稱", "a.txt", "台南_a.txt"),
            ("在開頭加上修改日期", "a.txt", "20261224_a.txt"),
            ("前面加上拍攝日期，用空格隔開", "a.txt", "20261224 a.txt"),
            (
                "前面加上修改日期，格式用年-月-日",
                "a.txt",
                "2026-12-24_a.txt",
            ),
            ("檔名前面加上今天的日期", "a.txt", "20261226_a.txt"),
            ("加上三位數流水號", "a.txt", "a_003.txt"),
            ("在前面加上流水號，從 5 開始", "a.txt", "007_a.txt"),
            ("加上編號，間隔10，兩位數", "a.txt", "a_21.txt"),
            ("加上流水號，從 001 開始編號", "a.txt", "a_003.txt"),
            ("加上流水號，放在最前面，不要補零", "a.txt", "3_a.txt"),
            ("加上「A」，放在後面", "a.txt", "aA.txt"),
            ("從 01 開始編號，用連字號分隔", "a.txt", "a-03.txt"),
            ("依拍攝日期排序，從001開始編號", "a.txt", "a_003.txt"),
            (
                "檔名改成拍攝日期加「台南旅行」加三位數流水號",
                "a.jpg",
                "20261224_台南旅行_003.jpg",
            ),
            ("重新命名為「照片」和流水號", "a.jpg", "照片_003.jpg"),
            ("檔名改成資料夾名稱-編號01", "a.jpg", "台南-03.jpg"),
            (
                "檔名改成「照片」加兩位數流水號，從 5 開始，用連字號分隔",
                "a.jpg",
                "照片-07.jpg",
            ),
            ("移除開頭的編號，從 001 開始編號", "07_甲.txt", "甲_003.txt"),
        ] {
            assert_eq!(run(text, name), expected, "{text}");
        }
        let two = read("刪除括號及內容再從01開始編號");
        assert_eq!(two.len(), 2);
        assert!(!two[0].is_clear() && two[1].is_clear());
    }

    #[test]
    fn details_of_numbers() {
        let number = |text: &str| {
            let clauses = read(text);
            assert_eq!(clauses.len(), 1, "{text}: {clauses:?}");
            assert!(clauses[0].is_clear(), "{text}: {clauses:?}");
            match &clauses[0].meaning {
                Meaning::Rules(rules) => rules[0].action.clone(),
                other => panic!("{other:?}"),
            }
        };
        assert!(matches!(
            number("從001開始編號，依拍攝日期排序"),
            Action::Number {
                numbering: Numbering {
                    order: NumberOrder::Taken,
                    descending: false,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            number("加上流水號，依拍攝日期排序，由新到舊"),
            Action::Number {
                numbering: Numbering {
                    order: NumberOrder::Taken,
                    descending: true,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            number("按照修改時間順序由新到舊編號"),
            Action::Number {
                numbering: Numbering {
                    order: NumberOrder::Modified,
                    descending: true,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            number("接續既有編號"),
            Action::Number {
                numbering: Numbering {
                    existing: Existing::Continue,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            number("加上流水號並填補缺號"),
            Action::Number {
                numbering: Numbering {
                    existing: Existing::FillGaps,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            number("每個資料夾重新編號"),
            Action::Number {
                per_folder: true,
                ..
            }
        ));
    }

    #[test]
    fn what_is_unclear_is_asked() {
        assert_eq!(
            ask("刪除方括號", "[甲]乙.txt"),
            (Question::Brackets, vec!["乙.txt".into(), "甲乙.txt".into()])
        );
        assert_eq!(
            ask("刪除括號裡的文字", "(甲)[乙]丙.txt"),
            (
                Question::Brackets,
                vec!["[乙]丙.txt".into(), "丙.txt".into()]
            )
        );
        assert_eq!(
            ask("移除數字", "1a2b3.txt"),
            (
                Question::WhichNumbers,
                vec!["a2b3.txt".into(), "1a2b.txt".into(), "ab.txt".into()]
            )
        );
        assert_eq!(ask("刪除空白", " a  b.txt").0, Question::WhichSpaces);
        assert_eq!(
            ask("加上「完」", "a.txt"),
            (Question::Where, vec!["完a.txt".into(), "a完.txt".into()])
        );
        assert_eq!(ask("前面加上日期", "a.txt").0, Question::WhichDate);
        assert_eq!(ask("數字補零", "a1.txt").0, Question::HowManyDigits);
        assert_eq!(ask("首字母大寫", "ab cd.txt").0, Question::WhichCase);
        // Text without quotation marks has to be confirmed.
        assert_eq!(
            ask("刪除台南旅行", "台南旅行1.txt"),
            (Question::ThisText, vec!["1.txt".into()])
        );
        assert_eq!(
            ask("把台南改成高雄", "台南1.txt"),
            (Question::ThisText, vec!["高雄1.txt".into()])
        );
        assert_eq!(
            ask("檔名改成「台南」", "a.txt"),
            (Question::AllTheSame, vec!["台南_003.txt".into()])
        );
    }

    #[test]
    fn what_is_not_understood_is_said() {
        let only = |text: &str| {
            let mut clauses = read(text);
            assert_eq!(clauses.len(), 1, "{text}: {clauses:?}");
            clauses.remove(0)
        };
        for text in [
            "把檔案變漂亮",
            "你好嗎",
            "旋轉照片九十度",
            "幫我想一個好名字",
        ] {
            assert!(!only(text).is_clear(), "{text}");
        }
        for (text, reason) in [
            ("刪除重複的檔案", Unsupported::DeletesFiles),
            ("把所有照片刪掉", Unsupported::DeletesFiles),
            ("移動到桌面資料夾", Unsupported::MovesFiles),
            ("只對 jpg 檔案加上「a」", Unsupported::Condition),
            ("依拍攝日期排序", Unsupported::OrderOnly),
        ] {
            assert_eq!(only(text).meaning, Meaning::Unsupported(reason), "{text}");
        }
        // The part that is understood does not hide the part that is not.
        let mixed = only("把方括號及內容刪掉但日期除外");
        assert!(matches!(mixed.meaning, Meaning::Rules(_)));
        assert!(mixed.left_over.is_some_and(|l| l.contains("除外")));
        let two = read("從 001 開始編號，然後唱一首歌");
        assert_eq!(two.len(), 2);
        assert!(two[0].is_clear() && !two[1].is_clear());
        assert_eq!(two[1].text, "唱一首歌");
        assert!(read("  ，。 ").is_empty());
    }

    #[test]
    fn harmless_statements() {
        for text in ["副檔名不變", "保留原檔名", "副檔名不要改"] {
            assert_eq!(read(text)[0].meaning, Meaning::Nothing, "{text}");
        }
    }

    #[test]
    fn numbers_in_words() {
        for (text, value) in [
            ("三", 3),
            ("十", 10),
            ("十二", 12),
            ("二十", 20),
            ("兩", 2),
            ("九十九", 99),
            ("007", 7),
        ] {
            assert_eq!(number(text), Some(value), "{text}");
        }
        assert_eq!(number("三四"), None);
        assert_eq!(number(""), None);
    }

    /// Every pattern compiles, and no mixture of words brings the reader down.
    #[test]
    fn any_mixture_of_words_can_be_read() {
        let words = [
            "把",
            "所有",
            "方括號",
            "括號",
            "裡面的文字",
            "刪掉",
            "移除",
            "「甲」",
            "「",
            "」",
            "IMG_",
            "從",
            "001",
            "開始編號",
            "流水號",
            "副檔名",
            "檔名",
            "改成",
            "小寫",
            "大寫",
            "全形",
            "半形",
            "簡體",
            "繁體",
            "前面",
            "後面",
            "加上",
            "日期",
            "拍攝",
            "第",
            "三",
            "個字",
            "到",
            "位數",
            "空格",
            "底線",
            "取代",
            "用",
            "補零",
            "只保留",
            "數字",
            "資料夾名稱",
            "排序",
            "依",
            "，",
            "、",
            "再",
            "並",
            "最後",
            "大小寫",
            "首字母",
            "整理",
            "unicode正規化",
            "\u{E000}",
            "\u{1}",
            "😀",
        ];
        let mut seed = 7usize;
        for length in 1..=9 {
            for _ in 0..150 {
                let text: String = (0..length)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
                        words[(seed >> 8) % words.len()]
                    })
                    .collect();
                for clause in read(&text) {
                    let options = match clause.meaning {
                        Meaning::Rules(rules) => vec![rules],
                        Meaning::Choice(_, options) => options,
                        _ => Vec::new(),
                    };
                    for rules in options {
                        assert!(Pipeline::compile(&arrange(rules)).is_ok(), "{text}");
                    }
                }
            }
        }
    }
}
