//! Drives the real interface headlessly: clicks, typing and the file system.
//! Everything happens inside a sandbox, which is also the only place the
//! folder tree starts from.

use std::path::Path;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use rn_app::App;
use rn_app::tree::{Place, PlaceKind};
use rn_config::{Language, Mode, Settings, Theme};
use rn_fs::testing::Sandbox;

type Gui = Harness<'static, App>;

/// The classic mode, which shows the rule cards.
fn start(sandbox: &Sandbox) -> Gui {
    start_in(sandbox, Mode::Classic)
}

/// Starts in the given mode unless there are settings already.
fn start_in(sandbox: &Sandbox, mode: Mode) -> Gui {
    let data = sandbox.dir("data");
    if !data.join("settings.json").exists() {
        Settings {
            language: Language::ZhTw,
            mode,
            ..Settings::default()
        }
        .save(&data)
        .unwrap();
    }
    let places = vec![Place::new(PlaceKind::Home, sandbox.root())];
    let mut gui = Harness::builder()
        .with_size(egui::vec2(1280.0, 760.0))
        .build_eframe(move |cc| App::with_places(cc, data, places));
    wait(&mut gui, |g| g.state().is_idle());
    gui
}

/// Steps the interface until `done`, as background work finishes.
#[track_caller]
fn wait(gui: &mut Gui, done: impl Fn(&Gui) -> bool) {
    for _ in 0..500 {
        gui.step();
        if done(gui) {
            gui.step();
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("interface did not reach the expected state");
}

#[track_caller]
fn settle(gui: &mut Gui) {
    gui.step();
    gui.step();
    wait(gui, |g| g.state().is_idle());
}

fn shows(gui: &Gui, label: &str) -> bool {
    gui.query_all_by_label(label).next().is_some()
}

#[track_caller]
fn click_as(gui: &mut Gui, role: Role, label: &str) {
    wait(gui, |g| g.query_by_role_and_label(role, label).is_some());
    gui.get_by_role_and_label(role, label).click();
    gui.step();
    gui.step();
}

#[track_caller]
fn click(gui: &mut Gui, label: &str) {
    click_as(gui, Role::Button, label);
}

#[track_caller]
fn check(gui: &mut Gui, label: &str) {
    click_as(gui, Role::CheckBox, label);
    settle(gui);
}

#[track_caller]
fn type_into(gui: &mut Gui, label: &str, text: &str) {
    gui.get_by_role_and_label(Role::TextInput, label).focus();
    gui.step();
    gui.get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    settle(gui);
}

/// Pastes a path into the path bar and presses Enter.
#[track_caller]
fn go_to(gui: &mut Gui, text: &str) {
    gui.key_press_modifiers(Modifiers::COMMAND, Key::L);
    gui.step();
    gui.step();
    gui.get_by_role_and_label(Role::TextInput, "位置")
        .type_text(text);
    gui.step();
    gui.key_press(Key::Enter);
    settle(gui);
}

#[track_caller]
fn open(gui: &mut Gui, folder: &Path) {
    go_to(gui, &folder.to_string_lossy());
    assert_eq!(gui.state().folder(), Some(folder));
}

fn button_enabled(gui: &Gui, label: &str) -> bool {
    !gui.get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .is_disabled()
}

/// The names of the listed items, in list order.
fn listed(gui: &Gui) -> Vec<String> {
    let rows = gui.state().rows();
    rows.iter()
        .filter(|r| r.matches)
        .map(|r| r.item.name.clone())
        .collect()
}

fn ticks(gui: &Gui) -> Vec<bool> {
    gui.state().rows().iter().map(|r| r.selected).collect()
}

fn files(sandbox: &Sandbox, names: &[&str]) {
    for name in names {
        sandbox.file(name, name);
    }
}

#[test]
fn choose_in_the_tree_filter_rename_and_undo() {
    let sandbox = Sandbox::new("gui-flow");
    files(
        &sandbox,
        &[
            "相簿/照片一.jpg",
            "相簿/照片二.jpg",
            "相簿/note 😀.txt",
            "相簿/子資料夾/inner.jpg",
        ],
    );
    let original = sandbox.names("相簿");
    let mut gui = start(&sandbox);
    assert!(!button_enabled(&gui, "重新命名…"));
    assert!(!button_enabled(&gui, "復原…"), "nothing has been renamed");

    // Choosing a folder lists it at once.
    click(&mut gui, "展開 使用者資料夾");
    settle(&mut gui);
    click(&mut gui, "相簿");
    settle(&mut gui);
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("相簿")));
    assert_eq!(listed(&gui), ["note 😀.txt", "照片一.jpg", "照片二.jpg"]);

    type_into(&mut gui, "篩選", "*.jpg");
    assert_eq!(listed(&gui), ["照片一.jpg", "照片二.jpg"]);
    assert!(shows(&gui, "已勾選 2 / 共 2 項"));

    // Typing into a card switches it on.
    type_into(&mut gui, "插入文字", "旅行_");
    check(&mut gui, "編號");
    assert!(
        shows(&gui, "旅行_照片一_001.jpg"),
        "preview shows the new name"
    );
    assert_eq!(sandbox.names("相簿"), original, "preview changes nothing");

    click(&mut gui, "重新命名…");
    wait(&mut gui, |g| shows(g, "確認重新命名計畫"));
    assert_eq!(sandbox.names("相簿"), original, "still only a plan");
    click(&mut gui, "確認執行");
    wait(&mut gui, |g| shows(g, "重新命名完成"));
    assert_eq!(
        sandbox.names("相簿"),
        [
            "note 😀.txt",
            "子資料夾",
            "旅行_照片一_001.jpg",
            "旅行_照片二_002.jpg"
        ]
    );
    click(&mut gui, "關閉");
    settle(&mut gui);
    // Renamed rows are unticked so the rules cannot be applied twice.
    let renamed_ticked = gui.state().rows().iter().any(|r| r.matches && r.selected);
    assert!(!renamed_ticked);
    assert!(shows(&gui, "已勾選 0 / 共 2 項"));

    // Undo from the bar at the bottom.
    wait(&mut gui, |g| button_enabled(g, "復原…"));
    click(&mut gui, "復原…");
    wait(&mut gui, |g| shows(g, "復原預覽"));
    assert!(
        gui.query_all_by_label_contains("這批變更執行於")
            .next()
            .is_some()
    );
    assert!(
        shows(&gui, "旅行_照片一_001.jpg  →  照片一.jpg"),
        "the undo lists every change before making it"
    );
    click(&mut gui, "確認復原");
    wait(&mut gui, |g| shows(g, "復原完成"));
    assert_eq!(sandbox.names("相簿"), original);
    click(&mut gui, "關閉");
    settle(&mut gui);
    assert_eq!(listed(&gui), ["照片一.jpg", "照片二.jpg"]);
    assert!(
        gui.state().rows().iter().all(|r| r.selected),
        "ticked again"
    );
    assert!(gui.state().rows().iter().all(|r| r.item.path.exists()));
    assert!(!button_enabled(&gui, "復原…"), "nothing left to undo");
}

#[test]
fn pasted_paths_subfolders_refresh_and_up() {
    let sandbox = Sandbox::new("gui-paths");
    files(&sandbox, &["work/a.txt", "work/deep/b.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    assert_eq!(listed(&gui), ["a.txt"]);

    check(&mut gui, "含子資料夾");
    assert_eq!(listed(&gui).len(), 2);
    assert!(shows(&gui, "deep"), "the folder column says where");

    // A file path, quoted as Explorer copies it, opens its folder.
    let file = sandbox.path("work/deep/b.txt");
    go_to(&mut gui, &format!("\"{}\"", file.display()));
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("work/deep")));

    sandbox.file("work/deep/c.txt", "c");
    gui.key_press(Key::F5);
    settle(&mut gui);
    assert_eq!(listed(&gui), ["b.txt", "c.txt"]);

    gui.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    settle(&mut gui);
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("work")));

    go_to(&mut gui, &sandbox.path("nowhere").to_string_lossy());
    assert!(gui.state().rows().is_empty());
    assert!(
        gui.query_all_by_label_contains("無法讀取資料夾")
            .next()
            .is_some()
    );
}

#[test]
fn cards_apply_from_top_to_bottom_with_keyboard_rename_and_undo() {
    let sandbox = Sandbox::new("gui-chain");
    files(&sandbox, &["work/IMG_001.TXT"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    assert_eq!(gui.state().preview().unwrap().plan.changes(), 0);

    type_into(&mut gui, "尋找", "IMG");
    type_into(&mut gui, "取代為", "photo");
    type_into(&mut gui, "插入文字", "2024_");
    check(&mut gui, "副檔名");
    assert!(shows(&gui, "2024_photo_001.txt"));
    // Switching a card off takes its change back.
    check(&mut gui, "取代");
    assert!(shows(&gui, "2024_IMG_001.txt"));
    check(&mut gui, "取代");

    gui.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    wait(&mut gui, |g| shows(g, "確認重新命名計畫"));
    click(&mut gui, "確認執行");
    wait(&mut gui, |g| shows(g, "重新命名完成"));
    assert_eq!(sandbox.names("work"), ["2024_photo_001.txt"]);
    click(&mut gui, "關閉");
    settle(&mut gui);

    gui.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    wait(&mut gui, |g| shows(g, "復原預覽"));
    click(&mut gui, "確認復原");
    wait(&mut gui, |g| shows(g, "復原完成"));
    assert_eq!(sandbox.names("work"), ["IMG_001.TXT"]);
}

#[test]
fn ticking_rows_one_by_one_in_a_range_and_all() {
    let sandbox = Sandbox::new("gui-ticks");
    files(&sandbox, &["w/f1.txt", "w/f2.txt", "w/f3.txt", "w/f4.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("w"));
    assert_eq!(ticks(&gui), [true; 4]);

    check(&mut gui, "勾選 f1.txt");
    gui.get_by_role_and_label(Role::CheckBox, "勾選 f3.txt")
        .click_modifiers(Modifiers::SHIFT);
    settle(&mut gui);
    assert_eq!(ticks(&gui), [false, false, false, true]);

    // Anywhere on a row toggles it.
    gui.get_all_by_label("f4.txt").next().unwrap().click();
    settle(&mut gui);
    assert_eq!(ticks(&gui), [false; 4]);

    check(&mut gui, "全部勾選");
    assert_eq!(ticks(&gui), [true; 4]);
    check(&mut gui, "全部勾選");
    assert_eq!(ticks(&gui), [false; 4]);
    gui.key_press_modifiers(Modifiers::COMMAND, Key::A);
    settle(&mut gui);
    assert_eq!(ticks(&gui), [true; 4]);

    // Reading the folder again keeps what was unticked.
    check(&mut gui, "勾選 f2.txt");
    gui.key_press(Key::F5);
    settle(&mut gui);
    assert_eq!(ticks(&gui), [true, false, true, true]);
}

#[test]
fn errors_disable_execution_until_resolved() {
    let sandbox = Sandbox::new("gui-errors");
    files(&sandbox, &["work/a1.txt", "work/a2.txt", "work/b.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "＋ 其他規則");
    click(&mut gui, "正規表示式");
    type_into(&mut gui, "樣式", r"\d");
    // Both files would become a.txt.
    assert_eq!(gui.state().preview().unwrap().plan.errors(), 2);
    assert!(!button_enabled(&gui, "重新命名…"));
    assert!(shows(&gui, "新名稱重複"));

    // The count in the status bar shows just those rows.
    assert!(shows(&gui, "b.txt"));
    gui.get_by_label("錯誤 2").click();
    settle(&mut gui);
    assert!(
        !shows(&gui, "b.txt"),
        "only the rows with problems are left"
    );

    click(&mut gui, "編輯");
    click(&mut gui, "取消勾選有問題的項目");
    settle(&mut gui);
    assert_eq!(ticks(&gui), [false, false, true]);
    assert!(!button_enabled(&gui, "重新命名…"));
}

#[test]
fn an_invalid_pattern_is_reported_not_executed() {
    let sandbox = Sandbox::new("gui-regex");
    files(&sandbox, &["work/a.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "＋ 其他規則");
    click(&mut gui, "正規表示式");
    type_into(&mut gui, "樣式", "(");
    assert!(gui.state().preview().is_none());
    assert!(!button_enabled(&gui, "重新命名…"));
    assert_eq!(sandbox.names("work"), ["a.txt"]);
}

#[test]
fn language_theme_and_last_folder_are_remembered() {
    let sandbox = Sandbox::new("gui-settings");
    files(&sandbox, &["work/a.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "檢視");
    click(&mut gui, "語言");
    click(&mut gui, "English");
    assert!(shows(&gui, "Rename…"));
    click(&mut gui, "View");
    click(&mut gui, "Theme");
    click(&mut gui, "Dark");
    let saved = Settings::load(&sandbox.path("data"));
    assert_eq!(saved.language, Language::En);
    assert_eq!(saved.theme, Theme::Dark);
    drop(gui);

    let mut gui = start(&sandbox);
    settle(&mut gui);
    assert!(shows(&gui, "Rename…"));
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("work")));
    assert_eq!(listed(&gui), ["a.txt"]);
}

#[test]
fn csv_names_drive_the_preview() {
    let sandbox = Sandbox::new("gui-csv");
    files(&sandbox, &["work/a.txt", "work/b.txt"]);
    let table = sandbox.file("table.csv", "a.txt,甲.txt\nnothing,x\n");
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    gui.state_mut().load_csv(&table);
    settle(&mut gui);
    assert!(shows(&gui, "甲.txt"));
    let preview = gui.state().preview().unwrap();
    assert_eq!((preview.plan.changes(), preview.csv_unused), (1, 1));
}

/// What the window system hands over for one dropped file.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the application never reads dropped content".into())
    }
}

/// Whether the list, the only wide area here, has a sideways scroll bar.
fn list_scrolls_sideways(gui: &Gui) -> bool {
    gui.query_all_by_role(Role::ScrollBar).any(|bar| {
        let rect = bar.rect();
        rect.width() > rect.height() && rect.width() > 300.0
    })
}

#[test]
fn the_list_fits_the_default_window_without_sideways_scrolling() {
    let sandbox = Sandbox::new("gui-fits");
    files(&sandbox, &["list/a.txt", "list/sub/b.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.dir("list"));
    gui.step();
    assert!(!list_scrolls_sideways(&gui), "flat list");
    // One column more.
    check(&mut gui, "含子資料夾");
    gui.step();
    assert!(!list_scrolls_sideways(&gui), "with the folder column");
}

fn drag(gui: &mut Gui, from: f32, to: f32) {
    let y = 400.0;
    gui.hover_at(egui::pos2(from, y));
    gui.step();
    gui.drag_at(egui::pos2(from, y));
    gui.step();
    gui.hover_at(egui::pos2(to, y));
    gui.step();
    gui.drop_at(egui::pos2(to, y));
    settle(gui);
}

#[test]
fn dragged_separators_resize_the_panels_and_are_remembered() {
    let sandbox = Sandbox::new("gui-separators");
    let data = sandbox.dir("data");
    let mut gui = start(&sandbox);
    let before = Settings::load(&data);
    // The tree's separator lies its width from the left edge, the rules'
    // separator theirs from the right.
    drag(&mut gui, before.tree_width, before.tree_width + 80.0);
    let rules_at = 1280.0 - before.rules_width;
    drag(&mut gui, rules_at, rules_at - 60.0);
    let after = Settings::load(&data);
    let (tree, rules) = (
        after.tree_width - before.tree_width,
        after.rules_width - before.rules_width,
    );
    assert!((tree - 80.0).abs() < 6.0, "tree grew by {tree}");
    assert!((rules - 60.0).abs() < 6.0, "rules grew by {rules}");
}

fn drop_on(gui: &mut Gui, paths: &[std::path::PathBuf]) {
    for path in paths {
        gui.input_mut()
            .dropped_files
            .push(std::sync::Arc::new(Dropped(path.clone())));
    }
}

#[test]
fn a_dropped_folder_is_opened_and_several_items_make_a_list() {
    let sandbox = Sandbox::new("gui-drop");
    files(&sandbox, &["work/a.txt", "work/b.txt"]);
    let single = sandbox.file("單一 😀.txt", "x");
    let mut gui = start(&sandbox);
    // A file is added itself; a folder contributes its content.
    drop_on(&mut gui, &[single, sandbox.path("work")]);
    wait(&mut gui, |g| {
        g.state().rows().len() == 3 && g.state().is_idle()
    });
    assert_eq!(gui.state().folder(), None);

    drop_on(&mut gui, &[sandbox.path("work")]);
    wait(&mut gui, |g| g.state().folder().is_some());
    settle(&mut gui);
    assert_eq!(listed(&gui), ["a.txt", "b.txt"]);
}

#[test]
fn an_interrupted_batch_is_offered_for_recovery_at_start() {
    use std::sync::atomic::AtomicBool;

    let sandbox = Sandbox::new("gui-recover");
    files(&sandbox, &["work/before.txt"]);
    let journals = sandbox.path("data").join("journals");
    // Perform a rename, then drop the final status to look like a crash.
    let proposal = rn_safety::Proposal {
        item: rn_fs::item_from_path(&sandbox.path("work/before.txt")).unwrap(),
        new_name: Ok("after.txt".into()),
    };
    let plan = rn_safety::check(
        vec![proposal],
        &rn_safety::Protection::default(),
        rn_safety::Check::Full,
    );
    let report = rn_journal::execute(
        &rn_journal::Disk,
        &journals,
        &plan.requests().unwrap(),
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    let text = std::fs::read_to_string(&report.journal).unwrap();
    let unfinished: String = text
        .lines()
        .filter(|l| !l.contains("\"status\""))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&report.journal, unfinished).unwrap();

    let mut gui = start(&sandbox);
    wait(&mut gui, |g| shows(g, "發現未完成的作業"));
    click(&mut gui, "檢視並復原…");
    wait(&mut gui, |g| shows(g, "復原預覽"));
    click(&mut gui, "確認復原");
    wait(&mut gui, |g| shows(g, "復原完成"));
    assert_eq!(sandbox.names("work"), ["before.txt"]);
}

fn new_names(gui: &Gui) -> Vec<String> {
    let plan = &gui.state().preview().expect("a preview").plan;
    plan.entries.iter().map(|e| e.new_name.clone()).collect()
}

#[test]
fn a_new_user_starts_in_the_smart_mode_and_every_mode_shares_the_rules() {
    let sandbox = Sandbox::new("gui-modes");
    files(&sandbox, &["work/IMG_1.JPG", "work/IMG_2.JPG"]);
    let data = sandbox.dir("data");
    // Nothing has been saved yet.
    let mut gui = start_in(&sandbox, Settings::load(&data).mode);
    assert_eq!(gui.state().mode(), Mode::Smart);
    assert!(shows(&gui, "三個步驟完成批次改名"));
    open(&mut gui, &sandbox.path("work"));

    // Nothing is chosen on the user's behalf.
    assert_eq!(gui.state().preview().unwrap().plan.changes(), 0);
    assert!(shows(
        &gui,
        "尚未選擇任何步驟。勾選上方的建議或工具即可預覽。"
    ));
    check(&mut gui, "移除共同開頭「IMG_」");
    assert_eq!(new_names(&gui), ["1.JPG", "2.JPG"]);
    click(&mut gui, "副檔名");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["1.jpg", "2.jpg"]);

    // Untick one row, then look at the same work in the other modes.
    check(&mut gui, "勾選 IMG_2.JPG");
    for (label, mode) in [("進階", Mode::Advanced), ("經典", Mode::Classic)] {
        click(&mut gui, label);
        settle(&mut gui);
        assert_eq!(gui.state().mode(), mode);
        assert_eq!(new_names(&gui), ["1.jpg"]);
        assert_eq!(ticks(&gui), [true, false]);
        assert!(shows(&gui, "移除開頭／結尾文字"));
    }
    gui.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    settle(&mut gui);
    assert_eq!(gui.state().mode(), Mode::Smart);
    // One name has nothing in common with others, but the step is still listed.
    click(&mut gui, "移除規則: 移除開頭的「IMG_」");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["IMG_1.jpg"]);

    click(&mut gui, "進階");
    settle(&mut gui);
    drop(gui);
    let gui = start(&sandbox);
    assert_eq!(gui.state().mode(), Mode::Advanced, "remembered");
}

#[test]
fn suggestions_follow_the_ticked_rows() {
    let sandbox = Sandbox::new("gui-suggest");
    files(&sandbox, &["work/a (2).txt", "work/b.txt", "work/会议.txt"]);
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("work"));
    let found = |gui: &Gui| gui.state().analysis().suggestions.len();
    assert_eq!(found(&gui), 2, "a copy mark and simplified characters");
    check(&mut gui, "移除複製標記");
    check(&mut gui, "簡體轉繁體");
    assert_eq!(new_names(&gui), ["a.txt", "b.txt", "會議.txt"]);
    check(&mut gui, "勾選 a (2).txt");
    assert_eq!(found(&gui), 1);
    assert_eq!(sandbox.names("work").len(), 3, "still only a preview");
    assert!(sandbox.path("work/a (2).txt").exists());
}

#[test]
fn one_click_tools_switch_on_off_and_replace_each_other() {
    let sandbox = Sandbox::new("gui-tools");
    files(&sandbox, &["work/a_b c.txt"]);
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "底線 _");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["a_b_c.txt"]);
    // Two answers to one question: the newer one counts.
    click(&mut gui, "連字號 -");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["a-b-c.txt"]);
    click(&mut gui, "大寫");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["A-B-C.txt"]);
    click(&mut gui, "移除規則: 英文轉大寫");
    settle(&mut gui);
    click(&mut gui, "連字號 -");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["a_b c.txt"]);
}

/// Drags over part of a name shown in the list.
fn select_text(gui: &mut Gui, name: &str, from: f32, to: f32) -> egui::Pos2 {
    let rect = gui.get_all_by_label(name).next().unwrap().rect();
    let at = |x: f32| egui::pos2(rect.left() + x, rect.center().y);
    gui.hover_at(at(from));
    gui.step();
    gui.drag_at(at(from));
    gui.step();
    gui.hover_at(at((from + to) / 2.0));
    gui.step();
    gui.hover_at(at(to));
    gui.step();
    gui.drop_at(at(to));
    gui.step();
    at((from + to) / 2.0)
}

fn right_click(gui: &mut Gui, pos: egui::Pos2) {
    gui.hover_at(pos);
    for pressed in [true, false] {
        gui.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        gui.step();
    }
    gui.step();
}

#[test]
fn selected_text_becomes_a_rule_for_every_ticked_name() {
    let sandbox = Sandbox::new("gui-pick");
    files(
        &sandbox,
        &["work/旅行👨‍👩‍👧一.jpg", "work/旅行👨‍👩‍👧二.jpg", "work/其他.jpg"],
    );
    let original = sandbox.names("work");
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("work"));

    // From the left edge to well within the first character or two.
    let at = select_text(&mut gui, "旅行👨‍👩‍👧一.jpg", 0.0, 26.0);
    assert_eq!(ticks(&gui), [true; 3], "selecting is not clicking");
    assert!(
        gui.query_all_by_label_contains("已選取「旅行」")
            .next()
            .is_some(),
        "the status bar tells what is selected"
    );
    right_click(&mut gui, at);
    click(&mut gui, "移除選取文字");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["其他.jpg", "👨‍👩‍👧一.jpg", "👨‍👩‍👧二.jpg"]);

    // In the new names, an edit acts on what the other rules left. Half an
    // emoji cannot be selected.
    let at = select_text(&mut gui, "👨‍👩‍👧一.jpg", 0.0, 12.0);
    right_click(&mut gui, at);
    click(&mut gui, "取代選取文字…");
    type_into(&mut gui, "取代為", "家");
    click(&mut gui, "套用");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["其他.jpg", "家一.jpg", "家二.jpg"]);
    assert_eq!(sandbox.names("work"), original);
}

#[test]
fn conflicts_and_warnings_can_be_shown_alone() {
    let sandbox = Sandbox::new("gui-filters");
    files(
        &sandbox,
        &["work/a1.txt", "work/a2.txt", "work/b.md", "work/c.md"],
    );
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "＋ 其他規則");
    click(&mut gui, "正規表示式");
    type_into(&mut gui, "樣式", r"\d");
    // A changed extension is worth a warning.
    click(&mut gui, "＋ 其他規則");
    click(&mut gui, "尋找與取代");
    let show = |gui: &mut Gui, label: &str| {
        gui.get_by_role_and_label(Role::ComboBox, "顯示").click();
        gui.step();
        gui.step();
        click(gui, label);
        settle(gui);
    };
    show(&mut gui, "只看衝突與錯誤");
    assert!(shows(&gui, "a1.txt") && !shows(&gui, "b.md"));
    show(&mut gui, "只看警告");
    assert!(shows(&gui, "沒有符合篩選條件的項目。"));
    show(&mut gui, "只看會變更");
    assert!(shows(&gui, "a2.txt") && !shows(&gui, "c.md"));
}

/// Presses at one place, moves over to another and lets go there.
fn drag_and_drop(gui: &mut Gui, from: egui::Pos2, to: egui::Pos2) {
    gui.hover_at(from);
    gui.step();
    gui.drag_at(from);
    gui.step();
    for part in [0.3, 0.7, 1.0] {
        gui.hover_at(from + (to - from) * part);
        gui.step();
    }
    gui.step();
    gui.drop_at(to);
    settle(gui);
}

fn center_of(gui: &Gui, role: Role, label: &str) -> egui::Pos2 {
    gui.get_by_role_and_label(role, label).rect().center()
}

#[test]
fn blocks_are_clicked_dragged_and_set_and_what_is_shown_is_done() {
    let sandbox = Sandbox::new("gui-blocks");
    files(
        &sandbox,
        &[
            "work/IMG_2.JPG",
            "work/IMG_10.JPG",
            "work/台南旅行_001.JPG",
            "work/台南旅行_003.JPG",
        ],
    );
    let mut gui = start_in(&sandbox, Mode::Smart);
    click(&mut gui, "檔名積木");
    assert!(shows(
        &gui,
        "點選下方的積木，或拖曳到這裡，組合出新的檔名。"
    ));
    open(&mut gui, &sandbox.path("work"));

    click(&mut gui, "加入 自訂文字");
    type_into(&mut gui, "文字", "台南旅行");
    click(&mut gui, "加入 _");
    click(&mut gui, "加入 流水號 001");
    settle(&mut gui);
    assert_eq!(
        new_names(&gui),
        [
            "台南旅行_001.JPG",
            "台南旅行_002.JPG",
            "台南旅行_003.JPG",
            "台南旅行_004.JPG"
        ]
    );
    // The number block is selected, so its settings are on screen.
    gui.get_by_role_and_label(Role::ComboBox, "既有編號")
        .click();
    gui.step();
    gui.step();
    click(&mut gui, "填補缺號");
    settle(&mut gui);
    let expected = [
        "台南旅行_002.JPG",
        "台南旅行_004.JPG",
        "台南旅行_001.JPG",
        "台南旅行_003.JPG",
    ];
    assert_eq!(new_names(&gui), expected);

    // Drag the number to the front and back to the end again.
    let number = center_of(&gui, Role::Button, "積木 3: 流水號 001");
    let text = gui.get_by_role_and_label(Role::Button, "積木 1: 台南旅行");
    let left = text.rect().left_center() + egui::vec2(2.0, 0.0);
    drag_and_drop(&mut gui, number, left);
    assert_eq!(new_names(&gui)[0], "001台南旅行_.JPG");
    let number = center_of(&gui, Role::Button, "積木 1: 流水號 001");
    let last = gui.get_by_role_and_label(Role::Button, "積木 3: _");
    let right = last.rect().right_center() + egui::vec2(30.0, 0.0);
    drag_and_drop(&mut gui, number, right);
    assert_eq!(new_names(&gui), expected);

    // Drag one of the offered blocks in, then take it out again.
    let folder = center_of(&gui, Role::Button, "加入 資料夾");
    drag_and_drop(&mut gui, folder, right + egui::vec2(60.0, 0.0));
    assert_eq!(new_names(&gui)[0], "台南旅行_001work.JPG");
    click(&mut gui, "移除積木");
    settle(&mut gui);

    click(&mut gui, "重新命名…");
    wait(&mut gui, |g| shows(g, "確認重新命名計畫"));
    click(&mut gui, "確認執行");
    wait(&mut gui, |g| shows(g, "重新命名完成"));
    assert_eq!(sandbox.read("work/台南旅行_002.JPG"), "work/IMG_2.JPG");
    assert_eq!(sandbox.read("work/台南旅行_004.JPG"), "work/IMG_10.JPG");
    assert_eq!(
        sandbox.read("work/台南旅行_001.JPG"),
        "work/台南旅行_001.JPG"
    );
}

#[test]
fn dragged_rows_decide_the_order_of_numbers() {
    let sandbox = Sandbox::new("gui-order");
    files(&sandbox, &["w/a.txt", "w/b.txt", "w/c.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("w"));
    check(&mut gui, "編號");
    assert_eq!(new_names(&gui), ["a_001.txt", "b_002.txt", "c_003.txt"]);

    // The grip is at the left edge of the list, before the tick box.
    let grip = |gui: &Gui, name: &str| {
        let label = format!("勾選 {name}");
        let tick = gui.get_by_role_and_label(Role::CheckBox, &label);
        tick.rect().left_center() - egui::vec2(16.0, 0.0)
    };
    let (from, to) = (grip(&gui, "c.txt"), grip(&gui, "a.txt"));
    drag_and_drop(&mut gui, from, to - egui::vec2(0.0, 5.0));
    assert_eq!(listed(&gui), ["c.txt", "a.txt", "b.txt"]);
    assert_eq!(new_names(&gui), ["c_001.txt", "a_002.txt", "b_003.txt"]);
    assert_eq!(ticks(&gui), [true; 3], "dragging does not untick");

    // The same from the menu, and reading the folder again keeps the order.
    let at = gui
        .get_all_by_label("b.txt")
        .next()
        .unwrap()
        .rect()
        .center();
    right_click(&mut gui, at);
    click(&mut gui, "上移一列");
    settle(&mut gui);
    sandbox.file("w/aa.txt", "new");
    gui.key_press(Key::F5);
    settle(&mut gui);
    assert_eq!(listed(&gui), ["c.txt", "b.txt", "a.txt", "aa.txt"]);
    // A click on a column title goes back to an order by that column.
    click(&mut gui, "原始名稱");
    settle(&mut gui);
    assert_eq!(listed(&gui), ["a.txt", "aa.txt", "b.txt", "c.txt"]);
}

#[test]
fn recipes_are_applied_filled_in_arranged_and_kept() {
    let sandbox = Sandbox::new("gui-recipes");
    files(&sandbox, &["work/報告  - 複製.DOCX"]);
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("work"));
    click(&mut gui, "下載檔案清理");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["報告.docx"]);

    // This one asks for two things and changes nothing until it has them.
    click(&mut gui, "政府標案文件命名");
    wait(&mut gui, |g| shows(g, "填寫配方內容：政府標案文件命名"));
    assert!(!button_enabled(&gui, "套用"));
    type_into(&mut gui, "案號", "113-01");
    type_into(&mut gui, "標案名稱", "導覽系統");
    click(&mut gui, "套用");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["113-01_導覽系統_01_報告  - 複製.DOCX"]);
    // Replaced rules can be brought back.
    gui.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["報告.docx"]);

    // Save, then edit, mark and move it.
    click(&mut gui, "配方");
    click(&mut gui, "將目前規則存成配方…");
    type_into(&mut gui, "配方名稱", "我的清理");
    click(&mut gui, "儲存");
    settle(&mut gui);
    click_as(&mut gui, Role::Link, "全部配方…");
    click(&mut gui, "上移: 我的清理");
    click(&mut gui, "收藏: 我的清理");
    click(&mut gui, "編輯: 我的清理");
    let role = Role::MultilineTextInput;
    gui.get_by_role_and_label(role, "說明").focus();
    gui.step();
    gui.get_by_role_and_label(role, "說明")
        .type_text("給下載資料夾");
    gui.step();
    click(&mut gui, "儲存");
    click(&mut gui, "複製: 我的清理");
    settle(&mut gui);
    assert!(shows(&gui, "給下載資料夾"));
    assert!(shows(&gui, "我的清理 複本"));
    click(
        &mut gui,
        "移出清單（檔案移到 removed 資料夾）: 我的清理 複本",
    );
    settle(&mut gui);
    assert!(!shows(&gui, "我的清理 複本"));
    assert_eq!(sandbox.names("data/presets/removed").len(), 1, "kept");
    click(&mut gui, "關閉");
    drop(gui);

    let mut gui = start(&sandbox);
    settle(&mut gui);
    click(&mut gui, "智慧");
    settle(&mut gui);
    assert!(shows(&gui, "我的清理"));
    assert!(!shows(&gui, "漫畫圖片流水號"), "favourites only");
}

#[test]
fn imported_recipes_join_the_list() {
    let sandbox = Sandbox::new("gui-import");
    files(&sandbox, &["work/a.txt"]);
    // As written by 0.1.1, without a description.
    let old = r#"{"format":"renamer-next-preset","version":1,"name":"舊預設集",
        "rules":[{"enabled":true,"target":"stem","action":{"type":"case","mode":"upper"}}]}"#;
    let old = sandbox.file("old.preset.json", old);
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("work"));
    gui.state_mut().import_recipes(&old);
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["A.txt"]);
    // Once is enough.
    gui.state_mut().import_recipes(&old);
    settle(&mut gui);
    assert_eq!(sandbox.names("data/presets").len(), 1);
    let broken = sandbox.file("broken.json", "{}");
    gui.state_mut().import_recipes(&broken);
    settle(&mut gui);
    assert!(
        gui.query_all_by_label_contains("不是有效的配方檔案")
            .next()
            .is_some()
    );
    assert_eq!(new_names(&gui), ["A.txt"]);
}

/// Double-clicks a new name, or types over the one being edited.
fn double_click(gui: &mut Gui, pos: egui::Pos2) {
    gui.hover_at(pos);
    gui.step();
    // A step is a quarter of a second, so a click has to fit in one.
    for _ in 0..2 {
        for pressed in [true, false] {
            gui.input_mut().events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        gui.step();
    }
    gui.step();
    gui.step();
}

fn type_name(gui: &mut Gui, text: &str) {
    gui.get_by_role_and_label(Role::TextInput, "編輯新名稱")
        .type_text(text);
    gui.step();
}

#[test]
fn names_typed_by_hand_lead_to_a_rule_for_the_others() {
    let sandbox = Sandbox::new("gui-manual");
    let names = ["w/IMG_3821.jpg", "w/IMG_3822.jpg", "w/IMG_3823.jpg"];
    files(&sandbox, &names);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("w"));

    // The second one is the new name of the first row.
    let cell = gui.get_all_by_label("IMG_3821.jpg").nth(1).unwrap();
    let at = cell.rect().left_center() + egui::vec2(20.0, 0.0);
    double_click(&mut gui, at);
    assert_eq!(ticks(&gui), [true; 3], "the clicks tick nothing");
    // Only the part before the extension is replaced.
    type_name(&mut gui, "台南旅遊_001");
    gui.key_press(Key::Escape);
    settle(&mut gui);
    assert_eq!(new_names(&gui)[0], "IMG_3821.jpg", "Escape gives it up");
    gui.key_press(Key::F2);
    gui.step();
    gui.step();
    type_name(&mut gui, "台南旅遊_001");
    gui.key_press(Key::Tab);
    settle(&mut gui);
    assert_eq!(new_names(&gui)[0], "台南旅遊_001.jpg");
    // Tab went on to the next row.
    type_name(&mut gui, "x");
    gui.key_press(Key::Enter);
    settle(&mut gui);
    assert_eq!(new_names(&gui)[1], "x.jpg");
    assert!(shows(&gui, "已手動輸入 2 個名稱"));

    // Nothing gives both of these names.
    click(&mut gui, "推算規則…");
    wait(&mut gui, |g| {
        g.query_all_by_label_contains("找不到能同時得到")
            .next()
            .is_some()
    });
    click(&mut gui, "關閉");
    // An empty name hands the row back to the rules.
    gui.key_press(Key::F2);
    gui.step();
    gui.step();
    gui.key_press_modifiers(Modifiers::COMMAND, Key::A);
    gui.step();
    gui.key_press(Key::Backspace);
    gui.step();
    gui.key_press(Key::Enter);
    settle(&mut gui);
    assert_eq!(new_names(&gui)[1], "IMG_3822.jpg");

    click(&mut gui, "推算規則…");
    wait(&mut gui, |g| shows(g, "套用所選規則"));
    assert_eq!(new_names(&gui)[1], "IMG_3822.jpg", "nothing is applied yet");
    assert!(
        gui.query_all_by_role(Role::RadioButton).count() > 1,
        "there is a choice"
    );
    click(&mut gui, "套用所選規則");
    settle(&mut gui);
    let expected = ["台南旅遊_001.jpg", "台南旅遊_002.jpg", "台南旅遊_003.jpg"];
    assert_eq!(new_names(&gui), expected);
    assert!(!shows(&gui, "已手動輸入 1 個名稱"));
    assert_eq!(sandbox.names("w").len(), 3);
    assert!(sandbox.path("w/IMG_3821.jpg").exists(), "only a preview");

    // The way back leads to the name as it was typed.
    gui.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    settle(&mut gui);
    assert_eq!(
        new_names(&gui),
        ["台南旅遊_001.jpg", "IMG_3822.jpg", "IMG_3823.jpg"]
    );

    // A name still being typed is part of what gets confirmed.
    let cell = gui.get_all_by_label("IMG_3823.jpg").nth(1).unwrap();
    let at = cell.rect().left_center() + egui::vec2(20.0, 0.0);
    double_click(&mut gui, at);
    type_name(&mut gui, "最後");
    gui.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    wait(&mut gui, |g| shows(g, "確認重新命名計畫"));
    click(&mut gui, "確認執行");
    wait(&mut gui, |g| shows(g, "重新命名完成"));
    assert_eq!(sandbox.read("w/台南旅遊_001.jpg"), names[0]);
    assert_eq!(sandbox.read("w/最後.jpg"), names[2]);
    assert!(sandbox.path("w/IMG_3822.jpg").exists());
    click(&mut gui, "關閉");
    settle(&mut gui);
    assert!(!shows(&gui, "已手動輸入 2 個名稱"), "used up");
}

#[test]
fn typed_names_are_checked_like_any_other() {
    let sandbox = Sandbox::new("gui-manual-check");
    files(&sandbox, &["w/a.txt", "w/b.txt", "w/c.txt"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("w"));
    for (row, name) in [(0, "b.txt"), (1, "CON.txt"), (2, "c?.txt")] {
        gui.state_mut().set_name(row, name);
        settle(&mut gui);
        assert_eq!(gui.state().preview().unwrap().plan.errors(), 1, "{name}");
        assert!(!button_enabled(&gui, "重新命名…"));
        gui.state_mut().set_name(row, "");
    }
    settle(&mut gui);
    assert_eq!(gui.state().preview().unwrap().plan.errors(), 0);
}

fn write_command(gui: &mut Gui, text: &str) {
    gui.key_press_modifiers(Modifiers::COMMAND, Key::K);
    gui.step();
    gui.step();
    let role = Role::MultilineTextInput;
    gui.get_by_role_and_label(role, "中文指令").type_text(text);
    gui.step();
    gui.step();
}

#[test]
fn an_instruction_becomes_rules_that_can_be_changed() {
    let sandbox = Sandbox::new("gui-command");
    files(&sandbox, &["w/[甲] 一.JPG", "w/二 [乙].JPG"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("w"));
    write_command(
        &mut gui,
        "把所有方括號及裡面的文字刪掉，從 001 開始編號，副檔名改成小寫。",
    );
    for step in [
        "1. 移除 [ ]【 】 及其內容",
        "2. 在結尾加上編號，從 001 起",
        "3. 副檔名轉小寫",
    ] {
        assert!(shows(&gui, step), "{step}");
    }
    assert_eq!(new_names(&gui), ["[甲] 一.JPG", "二 [乙].JPG"]);
    click(&mut gui, "套用規則");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["一_001.jpg", "二_002.jpg"]);
    assert_eq!(sandbox.names("w").len(), 2);
    assert!(sandbox.path("w/二 [乙].JPG").exists(), "only a preview");

    // A question has to be answered, and what is not understood is left out.
    write_command(&mut gui, "移除數字，讓檔名變漂亮，刪除所有檔案");
    assert!(shows(&gui, "請先選擇有疑問的項目。"));
    assert!(shows(&gui, "2. 無法理解這句話，不會執行。"));
    assert!(shows(&gui, "3. 本程式只改名稱，不會刪除檔案。"));
    assert!(!button_enabled(&gui, "略過看不懂的部分並套用"));
    click_as(&mut gui, Role::RadioButton, "移除所有數字");
    click_as(&mut gui, Role::RadioButton, "加到目前的規則");
    click(&mut gui, "略過看不懂的部分並套用");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["一_001.jpg", "二_002.jpg"]);

    // From the field in the smart mode.
    click(&mut gui, "智慧");
    settle(&mut gui);
    type_into(&mut gui, "中文指令", "在開頭加上「旅行_」");
    click(&mut gui, "解析…");
    assert!(shows(&gui, "1. 在開頭插入「旅行_」"));
    gui.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["旅行_[甲] 一.JPG", "旅行_二 [乙].JPG"]);
    // Escape changes nothing.
    write_command(&mut gui, "全部改成大寫");
    gui.key_press(Key::Escape);
    settle(&mut gui);
    assert!(!shows(&gui, "解析結果"));
    assert_eq!(new_names(&gui)[0], "旅行_[甲] 一.JPG");
}

#[test]
fn features_are_found_by_name_and_folders_are_remembered() {
    let sandbox = Sandbox::new("gui-search");
    files(&sandbox, &["一月/a.JPG", "二月/b.JPG"]);
    let mut gui = start(&sandbox);
    open(&mut gui, &sandbox.path("一月"));
    click(&mut gui, "收藏這個資料夾");
    open(&mut gui, &sandbox.path("二月"));

    let search = |gui: &mut Gui, text: &str| {
        gui.key_press_modifiers(Modifiers::COMMAND, Key::P);
        gui.step();
        gui.step();
        gui.get_by_role_and_label(Role::TextInput, "功能搜尋")
            .type_text(text);
        gui.step();
        gui.step();
    };
    search(&mut gui, "副檔名");
    click(&mut gui, "整理：副檔名");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["b.jpg"]);
    // Enter takes the first one; a folder is found by its name.
    search(&mut gui, "開啟資料夾 一月");
    gui.key_press(Key::Enter);
    settle(&mut gui);
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("一月")));
    search(&mut gui, "沒有這個");
    assert!(shows(&gui, "找不到符合的功能。"));
    gui.key_press(Key::Escape);
    settle(&mut gui);
    assert!(!shows(&gui, "找不到符合的功能。"));

    // Both lists are in the menu, and survive the program.
    drop(gui);
    let mut gui = start(&sandbox);
    settle(&mut gui);
    let label = |name: &str| {
        let path = sandbox.path(name).to_string_lossy().into_owned();
        let skipped = path.chars().count().saturating_sub(48);
        let end: String = path.chars().skip(skipped).collect();
        if skipped > 0 {
            format!("…{end}")
        } else {
            end
        }
    };
    click(&mut gui, "收藏與最近");
    let shown = |gui: &Gui, name: &str| gui.query_all_by_label(&label(name)).count();
    assert_eq!((shown(&gui, "一月"), shown(&gui, "二月")), (2, 1));
    click(&mut gui, &label("二月"));
    settle(&mut gui);
    assert_eq!(gui.state().folder(), Some(&*sandbox.path("二月")));
    click(&mut gui, "收藏與最近");
    click(&mut gui, "清除最近使用的資料夾");
    settle(&mut gui);
    let saved = Settings::load(&sandbox.path("data"));
    assert!(saved.recent_folders.is_empty());
    assert_eq!(saved.favourite_folders, [sandbox.path("一月")]);
}

#[test]
fn rules_are_dragged_into_another_order_and_used_again() {
    let sandbox = Sandbox::new("gui-rule-order");
    files(&sandbox, &["w/a.txt"]);
    let mut gui = start_in(&sandbox, Mode::Smart);
    open(&mut gui, &sandbox.path("w"));
    write_command(&mut gui, "在開頭加上「b」，把 b 改成 c");
    // Reading them put the replacement first.
    click(&mut gui, "套用規則");
    settle(&mut gui);
    assert_eq!(new_names(&gui), ["ba.txt"]);
    let grip = |gui: &Gui, number: usize| {
        center_of(gui, Role::Button, &format!("拖曳以調整規則順序: {number}"))
    };
    let (from, to) = (grip(&gui, 1), grip(&gui, 2));
    drag_and_drop(&mut gui, from, to + egui::vec2(0.0, 6.0));
    assert_eq!(new_names(&gui), ["ca.txt"], "now it comes after");
    // The same in the list of the advanced mode.
    click(&mut gui, "進階");
    settle(&mut gui);
    let rules = gui.state().rules();
    let place = |find: fn(&rn_core::Action) -> bool| {
        rules
            .iter()
            .position(|r| r.enabled && find(&r.action))
            .unwrap()
    };
    let insert = place(|a| matches!(a, rn_core::Action::AddText { .. }));
    let replace = place(|a| matches!(a, rn_core::Action::Replace { .. }));
    assert!(insert < replace);
    // Counted as they are seen, without the unused ones between them.
    let (from, to) = (grip(&gui, 2), grip(&gui, 1));
    drag_and_drop(&mut gui, from, to - egui::vec2(0.0, 6.0));
    assert_eq!(new_names(&gui), ["ba.txt"]);

    click(&mut gui, "重新命名…");
    wait(&mut gui, |g| shows(g, "確認重新命名計畫"));
    click(&mut gui, "確認執行");
    wait(&mut gui, |g| shows(g, "重新命名完成"));
    drop(gui);
    let book = rn_config::RecipeBook::load(&sandbox.path("data"));
    assert_eq!(book.recent_rules().len(), 1);
    assert_eq!(book.recent_rules()[0].len(), 2);
}

/// A name that is too long for its line gives way to the buttons after it.
#[test]
fn rule_names_keep_clear_of_the_buttons() {
    type Menu = (&'static str, &'static [&'static str]);
    const CHINESE: [Menu; 5] = [
        (
            "文字 ⏷",
            &[
                "正規表示式",
                "加入文字（前綴／後綴）",
                "移除開頭／結尾文字",
                "移除文字前方／後方",
            ],
        ),
        ("位置 ⏷", &["截取字元"]),
        ("清理 ⏷", &["移除開頭／結尾數字", "統一分隔符號"]),
        (
            "轉換 ⏷",
            &[
                "全形／半形轉換",
                "Unicode 正規化",
                "簡體／繁體轉換",
                "修改副檔名",
            ],
        ),
        ("編號與組合 ⏷", &["數字補零", "組合名稱（中繼資料）"]),
    ];
    const ENGLISH: [Menu; 5] = [
        (
            "Text ⏷",
            &[
                "Regular expression",
                "Add text (prefix or suffix)",
                "Remove a prefix or suffix",
                "Remove before or after a text",
            ],
        ),
        ("Position ⏷", &["Keep characters"]),
        ("Tidy ⏷", &["Remove leading or trailing numbers"]),
        (
            "Convert ⏷",
            &[
                "Full-width / half-width",
                "Simplified / Traditional Chinese",
                "Change extension",
            ],
        ),
        ("Number and build ⏷", &["Build name (metadata)"]),
    ];
    let words = [
        (
            Language::ZhTw,
            CHINESE,
            ["上移", "下移", "複製規則", "移除規則"],
            "套用於",
        ),
        (
            Language::En,
            ENGLISH,
            ["Move up", "Move down", "Duplicate rule", "Remove rule"],
            "Apply to",
        ),
    ];
    for (language, menus, buttons, target) in words {
        let sandbox = Sandbox::new("gui-names");
        let settings = Settings {
            language,
            mode: Mode::Advanced,
            ..Settings::default()
        };
        settings.save(&sandbox.dir("data")).unwrap();
        let mut gui = start_in(&sandbox, Mode::Advanced);
        for (menu, names) in menus {
            for name in names {
                click(&mut gui, menu);
                click(&mut gui, name);
                settle(&mut gui);
                let short = name.split(['（', '(']).next().unwrap().trim_end();
                let title = gui.get_by_role_and_label(Role::CheckBox, short).rect();
                assert!(title.width() > 60.0, "{name} is readable");
                for button in buttons {
                    let label = format!("{button}: {name}");
                    let button = gui.get_by_role_and_label(Role::Button, &label).rect();
                    assert!(
                        title.right() <= button.left() && button.right() < 1280.0,
                        "{label}: {title} and {button}"
                    );
                }
                for combo in gui.query_all_by_role_and_label(Role::ComboBox, target) {
                    assert!(!combo.rect().intersects(title), "{name} and the target");
                }
                click(&mut gui, &format!("{}: {name}", buttons[3]));
                settle(&mut gui);
            }
        }
    }
}
