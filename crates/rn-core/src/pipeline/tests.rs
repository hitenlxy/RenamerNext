use jiff::civil::DateTime;

use super::*;
use crate::case::CaseMode;
use crate::meta::{ExifData, Id3Data};
use crate::width::WidthOptions;

fn run_with(rules: &[Rule], name: &str, is_dir: bool, index: usize, meta: &Metadata) -> String {
    let pipeline = Pipeline::compile(rules).expect("rules compile");
    let input = NameInput {
        name,
        is_dir,
        parents: &["相簿".to_string(), "2026".to_string()],
        folder: 0,
        meta,
    };
    pipeline.apply(&input, index).expect("rules apply")
}

fn run(action: Action, name: &str) -> String {
    run_with(&[Rule::new(action)], name, false, 0, &Metadata::default())
}

fn replace(find: &str, with: &str, occurrence: Occurrence) -> Action {
    Action::Replace {
        find: find.into(),
        replace: with.into(),
        case_sensitive: false,
        occurrence,
    }
}

#[test]
fn splits_names() {
    assert_eq!(split_name("a.tar.gz", false), ("a.tar", Some("gz")));
    assert_eq!(split_name(".gitignore", false), (".gitignore", None));
    assert_eq!(split_name("name.", false), ("name.", None));
    assert_eq!(split_name("v1.2", true), ("v1.2", None));
}

#[test]
fn replace_occurrences() {
    assert_eq!(run(replace("a", "x", Occurrence::All), "AaA.a"), "xxx.a");
    assert_eq!(run(replace("a", "x", Occurrence::First), "aaa.a"), "xaa.a");
    assert_eq!(run(replace("a", "x", Occurrence::Last), "aaa.a"), "aax.a");
    // The find text and the replacement are literal.
    assert_eq!(
        run(replace("(1)", "$1", Occurrence::All), "f (1).txt"),
        "f $1.txt"
    );
}

#[test]
fn remove_text() {
    let remove = |text: &str, case_sensitive| Action::RemoveText {
        text: text.into(),
        case_sensitive,
    };
    assert_eq!(run(remove("copy_", false), "COPY_a_copy_b.txt"), "a_b.txt");
    assert_eq!(
        run(remove("copy_", true), "COPY_a_copy_b.txt"),
        "COPY_a_b.txt"
    );
    // The text is literal, and nothing to remove changes nothing.
    assert_eq!(run(remove("(1)", false), "照片 (1).jpg"), "照片 .jpg");
    assert_eq!(run(remove("", false), "a.txt"), "a.txt");
}

#[test]
fn wildcard_captures() {
    let action = Action::Wildcard {
        pattern: "*_*".into(),
        replacement: "$2_$1".into(),
        case_sensitive: false,
    };
    assert_eq!(
        run(action.clone(), "left_right_more.txt"),
        "right_more_left.txt"
    );
    assert_eq!(run(action, "nomatch.txt"), "nomatch.txt");
    let action = Action::Wildcard {
        pattern: "IMG_????".into(),
        replacement: "$1$2$3$4photo".into(),
        case_sensitive: false,
    };
    assert_eq!(run(action, "img_0042.jpg"), "0042photo.jpg");
}

#[test]
fn regex_groups_followed_by_text() {
    let action = Action::Regex {
        pattern: r"(\d+)".into(),
        replacement: "$1x".into(),
        case_sensitive: false,
        first_only: false,
    };
    assert_eq!(run(action, "a1b22.txt"), "a1xb22x.txt");
}

#[test]
fn invalid_regex_reports_the_rule() {
    let rules = [
        Rule::new(replace("a", "b", Occurrence::All)),
        Rule::new(Action::Regex {
            pattern: "(".into(),
            replacement: String::new(),
            case_sensitive: false,
            first_only: false,
        }),
    ];
    let error = Pipeline::compile(&rules).err().expect("must fail");
    assert_eq!(error.rule(), 1);
}

#[test]
fn positions_count_visible_characters() {
    // A family emoji is one visible character made of several code points.
    let name = "a👨‍👩‍👧b.txt";
    let add = |position| Action::AddText {
        text: "-".into(),
        position,
    };
    assert_eq!(run(add(Position::FromStart(2)), name), "a👨‍👩‍👧-b.txt");
    assert_eq!(run(add(Position::FromEnd(1)), name), "a👨‍👩‍👧-b.txt");
    assert_eq!(run(add(Position::FromStart(99)), name), "a👨‍👩‍👧b-.txt");
    let delete = Action::Delete {
        skip: 1,
        count: 1,
        from_end: false,
    };
    assert_eq!(run(delete, name), "ab.txt");
}

#[test]
fn delete_and_keep_from_either_end() {
    let delete = |skip, count, from_end| Action::Delete {
        skip,
        count,
        from_end,
    };
    assert_eq!(run(delete(0, 2, false), "abcdef.x"), "cdef.x");
    assert_eq!(run(delete(0, 2, true), "abcdef.x"), "abcd.x");
    assert_eq!(run(delete(1, 2, true), "abcdef.x"), "abcf.x");
    assert_eq!(run(delete(10, 2, true), "abc.x"), "abc.x");
    let keep = |skip, count, from_end| Action::Keep {
        skip,
        count,
        from_end,
    };
    assert_eq!(run(keep(1, 3, false), "abcdef.x"), "bcd.x");
    assert_eq!(run(keep(0, 2, true), "abcdef.x"), "ef.x");
}

#[test]
fn numbering_and_templates() {
    let number = Action::Number {
        start: 5,
        step: 5,
        padding: 3,
        separator: "_".into(),
        position: Position::Start,
        per_folder: false,
        numbering: Numbering::default(),
    };
    let meta = Metadata::default();
    assert_eq!(
        run_with(&[Rule::new(number)], "a.txt", false, 2, &meta),
        "015_a.txt"
    );
    let template = Action::template("{parent}-{n:2,10}-{orig}{{}}");
    assert_eq!(
        run_with(&[Rule::new(template)], "a.txt", false, 1, &meta),
        "相簿-11-a{}.txt"
    );
}

#[test]
fn metadata_tokens() {
    let meta = Metadata {
        exif: Some(ExifData {
            taken: DateTime::new(2024, 3, 5, 14, 7, 9, 0).ok(),
            model: Some("X/100".into()),
            ..Default::default()
        }),
        id3: Some(Id3Data {
            artist: Some("歌手".into()),
            track: Some(7),
            ..Default::default()
        }),
        ..Default::default()
    };
    let rules = [Rule::new(Action::template(
        "{exif.date:%Y-%m-%d_%H%M%S} {exif.model} {id3.artist} {id3.track:3}",
    ))];
    assert_eq!(
        run_with(&rules, "a.jpg", false, 0, &meta),
        "2024-03-05_140709 X_100 歌手 007.jpg"
    );
    let pipeline = Pipeline::compile(&rules).unwrap();
    assert!(pipeline.needs().exif && pipeline.needs().id3);
    let missing = pipeline.apply(
        &NameInput {
            name: "a.jpg",
            is_dir: false,
            parents: &[],
            folder: 0,
            meta: &Metadata::default(),
        },
        0,
    );
    assert_eq!(missing, Err(ApplyError::MissingValue("exif.date")));
    // Chinese text between the specifiers is kept as it is.
    let chinese = [Rule::new(Action::template("{exif.date:%Y年%m月%d日 %H時}"))];
    assert_eq!(
        run_with(&chinese, "a.jpg", false, 0, &meta),
        "2024年03月05日 14時.jpg"
    );
}

#[test]
fn extension_rules_and_targets() {
    let extension = |mode, value: &str| Action::Extension {
        mode,
        value: value.into(),
    };
    assert_eq!(run(extension(ExtensionMode::Lower, ""), "A.JPG"), "A.jpg");
    assert_eq!(
        run(extension(ExtensionMode::Replace, ".md"), "a.txt"),
        "a.md"
    );
    assert_eq!(
        run(extension(ExtensionMode::Append, "bak"), "a.txt"),
        "a.txt.bak"
    );
    assert_eq!(run(extension(ExtensionMode::Remove, ""), "a.txt"), "a");
    let meta = Metadata::default();
    // Folders never have an extension.
    assert_eq!(
        run_with(
            &[Rule::new(extension(ExtensionMode::Remove, ""))],
            "v1.2",
            true,
            0,
            &meta
        ),
        "v1.2"
    );
    let upper = Action::Case {
        mode: CaseMode::Upper,
    };
    assert_eq!(
        run_with(
            &[Rule::on(Target::Extension, upper.clone())],
            "a.txt",
            false,
            0,
            &meta
        ),
        "a.TXT"
    );
    assert_eq!(
        run_with(&[Rule::on(Target::Full, upper)], "a.txt", false, 0, &meta),
        "A.TXT"
    );
}

#[test]
fn rules_run_in_order_and_can_be_disabled() {
    let mut rules = vec![
        Rule::new(replace("a", "b", Occurrence::All)),
        Rule::new(replace("b", "c", Occurrence::All)),
    ];
    let meta = Metadata::default();
    assert_eq!(run_with(&rules, "ab.x", false, 0, &meta), "cc.x");
    rules.swap(0, 1);
    assert_eq!(run_with(&rules, "ab.x", false, 0, &meta), "bc.x");
    rules[0].enabled = false;
    assert_eq!(run_with(&rules, "ab.x", false, 0, &meta), "bb.x");
}

#[test]
fn cleanup_and_width() {
    let cleanup = Action::Cleanup {
        trim: true,
        collapse_spaces: true,
        remove_copy_suffix: true,
        remove_shortcut_suffix: false,
        remove_urls: false,
        collapse_separators: false,
    };
    assert_eq!(
        run(cleanup.clone(), "  report  v2 - 複製 (3).docx"),
        "report v2.docx"
    );
    assert_eq!(run(cleanup.clone(), "photo - Copy (2).jpg"), "photo.jpg");
    assert_eq!(run(cleanup, "(1).txt"), "(1).txt");
    let half = Action::Width {
        to_full: false,
        options: WidthOptions::default(),
    };
    assert_eq!(run(half, "ＡＢＣ　１２３.txt"), "ABC 123.txt");
}

#[test]
fn rules_round_trip_through_json() {
    let rules = vec![
        Rule::new(Action::AddText {
            text: "前綴".into(),
            position: Position::FromStart(2),
        }),
        Rule::on(
            Target::Full,
            Action::Width {
                to_full: true,
                options: WidthOptions::default(),
            },
        ),
    ];
    let json = serde_json::to_string(&rules).unwrap();
    assert_eq!(serde_json::from_str::<Vec<Rule>>(&json).unwrap(), rules);
}

#[test]
fn runaway_growth_is_rejected() {
    let rules = vec![Rule::new(replace("a", &"a".repeat(100), Occurrence::All)); 4];
    let pipeline = Pipeline::compile(&rules).unwrap();
    let result = pipeline.apply(
        &NameInput {
            name: "aaaaaaaaaa",
            is_dir: false,
            parents: &[],
            folder: 0,
            meta: &Metadata::default(),
        },
        0,
    );
    assert_eq!(result, Err(ApplyError::TooLong));
}

#[test]
fn affixes_and_cuts() {
    let affix = |prefix: &str, suffix: &str| Action::RemoveAffix {
        prefix: prefix.into(),
        suffix: suffix.into(),
        case_sensitive: false,
    };
    // Only at the ends, unlike removing the text everywhere.
    assert_eq!(run(affix("img_", ""), "IMG_a_img_b.jpg"), "a_img_b.jpg");
    assert_eq!(run(affix("", "_v1"), "v1_a_v1.jpg"), "v1_a.jpg");
    assert_eq!(run(affix("a", "a"), "a.jpg"), "a.jpg");
    let cut = |after, include_marker| Action::Cut {
        marker: "-".into(),
        after,
        include_marker,
        case_sensitive: false,
    };
    assert_eq!(run(cut(false, false), "a-b-c.x"), "-b-c.x");
    assert_eq!(run(cut(false, true), "a-b-c.x"), "b-c.x");
    assert_eq!(run(cut(true, false), "a-b-c.x"), "a-.x");
    assert_eq!(run(cut(true, true), "a-b-c.x"), "a.x");
    assert_eq!(run(cut(true, true), "abc.x"), "abc.x");
}

#[test]
fn normal_forms_and_extension_spelling() {
    let form = |form| Action::Normalize { form };
    assert_eq!(
        run(form(NormalForm::Nfc), "Cafe\u{301}①.txt"),
        "Caf\u{e9}①.txt"
    );
    assert_eq!(run(form(NormalForm::Nfkc), "①ﬁ㎏.txt"), "1fikg.txt");
    let unify = Action::Extension {
        mode: ExtensionMode::Unify,
        value: String::new(),
    };
    assert_eq!(run(unify.clone(), "a.JPEG"), "a.jpg");
    assert_eq!(run(unify, "a.Docx"), "a.docx");
}

#[test]
fn rules_written_by_older_versions_still_load() {
    let old = r#"[{"enabled":true,"target":"stem","action":{"type":"cleanup","trim":true,
        "collapse_spaces":false,"remove_copy_suffix":true}}]"#;
    let rules: Vec<Rule> = serde_json::from_str(old).unwrap();
    assert_eq!(
        run_with(&rules, " a - Copy.txt", false, 0, &Metadata::default()),
        "a.txt"
    );
}
