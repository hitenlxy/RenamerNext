//! Finds a feature by its name: menu entries, tools, rules, recipes and folders.

use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::{Align, Key, Label, Layout, Modifiers, RichText, Sense, TextEdit, Ui, WidgetInfo, vec2};
use rn_config::{Language, Mode, Theme};
use rn_core::{Action as RuleAction, Rule};

use crate::app::{Action, App, CommandForm, Dialog, SortKey};
use crate::ui::dialogs::modal;
use crate::ui::{rules, smart};

/// What happens when an entry is chosen.
#[derive(Clone)]
enum Run {
    Do(fn(&mut App)),
    Act(fn() -> Action),
    /// Switches a one-click tool on or off.
    Tool(usize, usize),
    Add(RuleAction),
    Recipe(String),
    Folder(PathBuf),
}

struct Feature {
    /// Where it is found otherwise.
    group: &'static str,
    label: String,
    keys: &'static str,
    enabled: bool,
    run: Run,
}

fn features(app: &App) -> Vec<Feature> {
    let s = app.text();
    let idle = app.busy.is_none();
    let listed = idle && !app.rows.is_empty();
    let mut all = Vec::new();
    let mut add = |group, label: &str, keys, enabled, run| {
        all.push(Feature {
            group,
            label: label.trim_end_matches('…').to_string(),
            keys,
            enabled,
            run,
        });
    };
    let act = Run::Act;
    let run = Run::Do;

    add(s.menu_edit, s.command, "Ctrl+K", true, run(open_command));
    add(
        s.menu_file,
        s.rename,
        "Ctrl+Enter",
        app.can_rename(),
        run(App::request_rename),
    );
    add(
        s.menu_history,
        s.undo_last,
        "Ctrl+Z",
        app.can_undo(),
        run(App::undo_last),
    );
    add(
        s.menu_file,
        s.open_folder,
        "Ctrl+O",
        idle,
        act(|| Action::OpenFolder),
    );
    add(
        s.menu_file,
        s.add_files,
        "",
        idle,
        act(|| Action::PickFiles),
    );
    add(
        s.menu_file,
        s.add_folder,
        "",
        idle,
        act(|| Action::AddFolderContents),
    );
    add(s.menu_file, s.refresh, "F5", idle, run(App::reload));
    add(
        s.menu_file,
        s.up,
        "Alt+↑",
        idle && app.folder.is_some(),
        run(App::go_up),
    );
    add(
        s.menu_file,
        s.location,
        "Ctrl+L",
        idle,
        run(|a| a.focus_path = true),
    );
    add(
        s.menu_file,
        s.mask_label,
        "Ctrl+F",
        true,
        run(|a| a.focus_mask = true),
    );
    let favourite = match &app.folder {
        Some(folder) if app.settings.is_favourite(folder) => s.folder_unfavourite,
        _ => s.folder_favourite,
    };
    add(
        s.menu_file,
        favourite,
        "",
        app.folder.is_some(),
        run(App::toggle_favourite_folder),
    );
    add(
        s.menu_file,
        s.import_csv,
        "",
        idle,
        act(|| Action::ImportCsv),
    );
    add(
        s.menu_file,
        s.export_csv,
        "",
        listed,
        act(|| Action::ExportCsv),
    );
    if app.csv.is_some() {
        add(s.menu_file, s.close_csv, "", true, run(App::close_csv));
    }
    add(
        s.menu_edit,
        s.edit_name,
        "F2",
        listed,
        run(App::edit_current),
    );
    let typed = idle && !app.manual.is_empty();
    add(s.menu_edit, s.guess, "", typed, run(App::request_guess));
    add(
        s.menu_edit,
        s.select_all,
        "Ctrl+A",
        listed,
        run(|a| a.tick_all(true)),
    );
    add(
        s.menu_edit,
        s.select_none,
        "",
        listed,
        run(|a| a.tick_all(false)),
    );
    add(
        s.menu_edit,
        s.invert_ticks,
        "",
        listed,
        run(App::invert_ticks),
    );
    add(
        s.menu_edit,
        s.deselect_problems,
        "",
        listed,
        run(App::deselect_problems),
    );
    add(
        s.menu_edit,
        s.remove_selected,
        "",
        listed,
        run(App::remove_ticked),
    );
    add(s.menu_edit, s.clear_list, "", listed, run(App::clear_list));
    add(s.menu_edit, s.reset_rules, "", true, run(App::reset_rules));
    let back = app.can_bring_back_rules();
    add(
        s.menu_edit,
        s.rules_back,
        "Ctrl+Shift+Z",
        back,
        run(App::bring_back_rules),
    );

    let mode = |mode| match mode {
        Mode::Smart => Run::Do(|a| a.set_mode(Mode::Smart)),
        Mode::Classic => Run::Do(|a| a.set_mode(Mode::Classic)),
        Mode::Advanced => Run::Do(|a| a.set_mode(Mode::Advanced)),
    };
    add(s.mode, s.mode_smart, "Ctrl+1", true, mode(Mode::Smart));
    add(s.mode, s.mode_classic, "Ctrl+2", true, mode(Mode::Classic));
    add(
        s.mode,
        s.mode_advanced,
        "Ctrl+3",
        true,
        mode(Mode::Advanced),
    );
    add(
        s.menu_view,
        s.blocks,
        "Ctrl+B",
        true,
        run(|a| {
            a.settings.show_blocks = !a.settings.show_blocks;
        }),
    );
    add(
        s.menu_view,
        s.show_tree,
        "",
        true,
        run(|a| {
            a.settings.show_browser = !a.settings.show_browser;
        }),
    );
    add(
        s.menu_view,
        s.include_hidden,
        "",
        idle,
        run(|a| {
            a.settings.include_hidden = !a.settings.include_hidden;
        }),
    );
    add(
        s.menu_view,
        s.recursive,
        "",
        idle,
        run(|a| {
            a.settings.recursive = !a.settings.recursive;
        }),
    );
    add(
        s.theme,
        s.light,
        "",
        true,
        run(|a| a.settings.theme = Theme::Light),
    );
    add(
        s.theme,
        s.dark,
        "",
        true,
        run(|a| a.settings.theme = Theme::Dark),
    );
    add(
        s.theme,
        s.system,
        "",
        true,
        run(|a| a.settings.theme = Theme::System),
    );
    add(
        s.language,
        "繁體中文",
        "",
        true,
        run(|a| a.settings.language = Language::ZhTw),
    );
    add(
        s.language,
        "English",
        "",
        true,
        run(|a| a.settings.language = Language::En),
    );
    add(
        s.sort_by,
        s.column_original,
        "",
        listed,
        run(|a| a.sort_by(SortKey::Name)),
    );
    add(
        s.sort_by,
        s.column_folder,
        "",
        listed,
        run(|a| a.sort_by(SortKey::Folder)),
    );
    add(
        s.sort_by,
        s.column_modified,
        "",
        listed,
        run(|a| a.sort_by(SortKey::Modified)),
    );
    add(
        s.sort_by,
        s.column_size,
        "",
        listed,
        run(|a| a.sort_by(SortKey::Size)),
    );

    add(
        s.recipes,
        s.recipes_manage,
        "",
        true,
        run(|a| a.dialog = Some(Dialog::Recipes)),
    );
    add(
        s.recipes,
        s.recipe_import,
        "",
        true,
        act(|| Action::ImportRecipes),
    );
    add(s.menu_history, s.history, "", idle, run(App::open_history));
    add(
        s.menu_help,
        s.help,
        "F1",
        true,
        run(|a| a.dialog = Some(Dialog::Help)),
    );

    for (g, group) in smart::groups(s).into_iter().enumerate() {
        for (t, tool) in group.tools.iter().enumerate() {
            add(group.title, tool.label, "", true, Run::Tool(g, t));
        }
    }
    for (_, kinds) in rules::new_actions(s) {
        for action in kinds {
            let label = rules::title(s, &action);
            add(s.search_add_rule, label, "", true, Run::Add(action));
        }
    }
    for recipe in &app.recipes {
        let run = Run::Recipe(recipe.id.clone());
        add(s.recipes, &recipe.preset.name, "", true, run);
    }
    let settings = &app.settings;
    let mut folders: Vec<&PathBuf> = settings.favourite_folders.iter().collect();
    folders.extend(
        settings
            .recent_folders
            .iter()
            .filter(|f| !settings.is_favourite(f)),
    );
    for folder in folders {
        let label = folder.to_string_lossy();
        add(
            s.search_folder,
            &label,
            "",
            idle,
            Run::Folder(folder.clone()),
        );
    }
    all
}

pub(super) fn open_command(app: &mut App) {
    app.dialog = Some(Dialog::Command(CommandForm::default()));
}

/// Features whose group and name hold every word typed, those that start with
/// it first.
fn matching(all: Vec<Feature>, text: &str) -> Vec<Feature> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut found: Vec<Feature> = all
        .into_iter()
        .filter(|f| {
            let name = format!("{} {} {}", f.group, f.label, f.keys).to_lowercase();
            words.iter().all(|w| name.contains(w))
        })
        .collect();
    if let Some(first) = words.first() {
        found.sort_by_key(|f| {
            let label = f.label.to_lowercase();
            (
                !f.enabled,
                !label.starts_with(first),
                !label.contains(first),
            )
        });
    }
    found
}

pub(super) fn show(
    app: &mut App,
    ctx: &egui::Context,
    mut text: String,
    mut chosen: usize,
    actions: &mut Vec<Action>,
) -> Option<Dialog> {
    let s = app.text();
    let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let (down, up) = (key(Key::ArrowDown), key(Key::ArrowUp));
    let enter = key(Key::Enter);
    let mut run = None;
    let mut close = false;
    let dismissed = modal(ctx, 560.0, |ui| {
        ui.heading(s.search_title);
        let field = ui.add(
            TextEdit::singleline(&mut text)
                .hint_text(s.search_hint)
                .desired_width(f32::INFINITY),
        );
        field.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, s.search_title));
        field.request_focus();
        if field.changed() {
            chosen = 0;
        }
        let found = matching(features(app), &text);
        if down {
            chosen += 1;
        }
        if up {
            chosen = chosen.saturating_sub(1);
        }
        chosen = chosen.min(found.len().saturating_sub(1));
        ui.add_space(4.0);
        if found.is_empty() {
            ui.weak(s.search_none);
        }
        let height = (ctx.content_rect().height() - 200.0).clamp(120.0, 420.0);
        ui.spacing_mut().scroll.floating_allocated_width = 9.0;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (i, feature) in found.iter().enumerate() {
                    let response = line(ui, feature, i == chosen);
                    if i == chosen && (up || down) {
                        response.scroll_to_me(None);
                    }
                    if feature.enabled && (response.clicked() || (enter && i == chosen)) {
                        run = Some(feature.run.clone());
                    }
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            close = ui.button(s.close).clicked();
            ui.weak(s.search_keys);
        });
    });
    if let Some(run) = run {
        perform(app, ctx, run, actions);
        return None;
    }
    (!close && !dismissed).then_some(Dialog::Search { text, chosen })
}

fn line(ui: &mut Ui, feature: &Feature, chosen: bool) -> egui::Response {
    let sense = if feature.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), sense);
    let label = format!("{}：{}", feature.group, feature.label);
    response.widget_info(|| WidgetInfo::selected(Role::Button, feature.enabled, chosen, &label));
    let visuals = ui.visuals();
    if chosen {
        ui.painter()
            .rect_filled(rect, 4.0, visuals.selection.bg_fill);
    } else if response.hovered() && feature.enabled {
        ui.painter()
            .rect_filled(rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let inside = egui::UiBuilder::new()
        .max_rect(rect.shrink2(vec2(6.0, 0.0)))
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(inside, |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.weak(feature.group);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.weak(feature.keys);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let mut text = RichText::new(&feature.label);
                if !feature.enabled {
                    text = text.weak();
                }
                ui.add(Label::new(text).truncate());
            });
        });
    });
    response
}

fn perform(app: &mut App, ctx: &egui::Context, run: Run, actions: &mut Vec<Action>) {
    match run {
        Run::Do(what) => {
            let before = app.settings.clone();
            what(app);
            app.settings_changed(ctx, &before);
        }
        Run::Act(action) => actions.push(action()),
        Run::Tool(group, tool) => smart::use_tool(app, group, tool),
        Run::Add(action) => {
            app.set_mode(Mode::Advanced);
            app.rules.push(Rule::new(action));
            app.touch();
        }
        Run::Recipe(id) => app.use_recipe(&id),
        Run::Folder(folder) => app.open_folder(folder),
    }
}

/// How a folder is shown in a menu: its name, then where it is.
pub(super) fn folder_label(folder: &Path) -> String {
    const SHOWN: usize = 48;
    let whole = folder.to_string_lossy();
    let count = whole.chars().count();
    if count <= SHOWN {
        return whole.into_owned();
    }
    let end: String = whole.chars().skip(count - SHOWN).collect();
    format!("…{end}")
}
