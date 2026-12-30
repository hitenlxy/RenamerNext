//! The menu bar.

use egui::{Align, Button, Layout, Ui};
use rn_config::{Language, Mode, Theme};

use crate::app::{Action, App, Dialog, RecipeForm, SortKey};
use crate::cards::configured;
use crate::theme;
use crate::ui::recipes::in_words;
use crate::ui::{pathbar, search};

/// A menu entry that closes its menu when chosen.
pub(super) fn entry(ui: &mut Ui, enabled: bool, label: &str, shortcut: &str) -> bool {
    let mut button = Button::new(label);
    if !shortcut.is_empty() {
        button = button.shortcut_text(shortcut);
    }
    let clicked = ui.add_enabled(enabled, button).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

pub(super) fn show(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let before = app.settings.clone();
    egui::MenuBar::new().ui(ui, |ui| {
        file_menu(app, ui, actions);
        edit_menu(app, ui);
        view_menu(app, ui);
        recipes_menu(app, ui, actions);
        history_menu(app, ui);
        help_menu(app, ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| modes(app, ui));
    });
    app.settings_changed(ui.ctx(), &before);
}

/// The three ways to work, always one click away.
fn modes(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let mut chosen = None;
    // Laid out from the right.
    for (mode, label, help) in [
        (Mode::Advanced, s.mode_advanced, s.mode_advanced_help),
        (Mode::Classic, s.mode_classic, s.mode_classic_help),
        (Mode::Smart, s.mode_smart, s.mode_smart_help),
    ] {
        let active = app.mode() == mode;
        if theme::chip(ui, active, label).on_hover_text(help).clicked() {
            chosen = Some(mode);
        }
    }
    ui.weak(s.mode);
    ui.separator();
    let open = app.settings.show_blocks;
    let toggle = theme::chip(ui, open, s.blocks);
    if toggle.on_hover_text(s.blocks_toggle_help).clicked() {
        app.settings.show_blocks = !open;
    }
    if let Some(mode) = chosen {
        app.set_mode(mode);
    }
}

fn file_menu(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let s = app.text();
    let idle = app.busy.is_none();
    ui.menu_button(s.menu_file, |ui| {
        if entry(ui, idle, s.open_folder, "Ctrl+O") {
            actions.push(Action::OpenFolder);
        }
        if entry(ui, idle, s.add_files, "") {
            actions.push(Action::PickFiles);
        }
        if entry(ui, idle, s.add_folder, "") {
            actions.push(Action::AddFolderContents);
        }
        ui.menu_button(s.folder_menu, |ui| pathbar::folders(app, ui));
        if entry(ui, idle, s.refresh, "F5") {
            app.reload();
        }
        ui.separator();
        if entry(ui, idle, s.import_csv, "") {
            actions.push(Action::ImportCsv);
        }
        if entry(ui, !app.rows.is_empty(), s.export_csv, "") {
            actions.push(Action::ExportCsv);
        }
        if entry(ui, app.csv.is_some(), s.close_csv, "") {
            app.close_csv();
        }
        ui.separator();
        if entry(ui, true, s.exit, "Alt+F4") {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
}

fn edit_menu(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let listed = app.busy.is_none() && !app.rows.is_empty();
    ui.menu_button(s.menu_edit, |ui| {
        if entry(ui, true, s.command, "Ctrl+K") {
            search::open_command(app);
        }
        if entry(ui, listed, s.edit_name, "F2") {
            app.edit_current();
        }
        if entry(ui, listed && !app.manual.is_empty(), s.guess, "") {
            app.request_guess();
        }
        ui.separator();
        if entry(ui, listed, s.select_all, "Ctrl+A") {
            app.tick_all(true);
        }
        if entry(ui, listed, s.select_none, "") {
            app.tick_all(false);
        }
        if entry(ui, listed, s.invert_ticks, "") {
            app.invert_ticks();
        }
        if entry(ui, listed, s.deselect_problems, "") {
            app.deselect_problems();
        }
        ui.separator();
        if entry(ui, listed, s.remove_selected, "") {
            app.remove_ticked();
        }
        if entry(ui, listed, s.clear_list, "") {
            app.clear_list();
        }
        ui.separator();
        if entry(ui, true, s.reset_rules, "") {
            app.reset_rules();
        }
        if entry(ui, app.can_bring_back_rules(), s.rules_back, "Ctrl+Shift+Z") {
            app.bring_back_rules();
        }
    });
}

fn view_menu(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let mut sort = None;
    ui.menu_button(s.menu_view, |ui| {
        theme::menu_choice(ui, |ui| {
            ui.checkbox(&mut app.settings.show_browser, s.show_tree)
        });
        theme::menu_choice(ui, |ui| {
            ui.checkbox(&mut app.settings.show_blocks, s.blocks)
        });
        theme::menu_choice(ui, |ui| {
            ui.checkbox(&mut app.settings.include_hidden, s.include_hidden)
        });
        ui.separator();
        ui.menu_button(s.sort_by, |ui| {
            for (key, label) in [
                (SortKey::Name, s.column_original),
                (SortKey::Folder, s.column_folder),
                (SortKey::Modified, s.column_modified),
                (SortKey::Size, s.column_size),
            ] {
                if entry(ui, true, label, "") {
                    sort = Some(key);
                }
            }
        });
        ui.menu_button(s.theme, |ui| {
            for (theme, label) in [
                (Theme::Light, s.light),
                (Theme::Dark, s.dark),
                (Theme::System, s.system),
            ] {
                if ui
                    .selectable_value(&mut app.settings.theme, theme, label)
                    .clicked()
                {
                    ui.close();
                }
            }
        });
        ui.menu_button(s.zoom, |ui| {
            let now = ui.ctx().zoom_factor();
            for percent in [80, 90, 100, 110, 125, 150] {
                let zoom = percent as f32 / 100.0;
                let current = (now - zoom).abs() < 0.005;
                if ui
                    .selectable_label(current, format!("{percent}%"))
                    .clicked()
                {
                    ui.ctx().set_zoom_factor(zoom);
                    ui.close();
                }
            }
        });
        ui.menu_button(s.language, |ui| {
            for (language, label) in [(Language::ZhTw, "繁體中文"), (Language::En, "English")] {
                if ui
                    .selectable_value(&mut app.settings.language, language, label)
                    .clicked()
                {
                    ui.close();
                }
            }
        });
    });
    if let Some(key) = sort {
        app.sort_by(key);
    }
}

/// What was used last: recipes, then rules as they were when files were renamed.
fn recent(app: &mut App, ui: &mut Ui) {
    const SHOWN: usize = 42;
    let s = app.text();
    let mut chosen = None;
    ui.menu_button(s.recipes_recent, |ui| {
        let ids = app.book.recent();
        let recipes: Vec<_> = ids
            .iter()
            .filter_map(|id| app.recipes.iter().find(|r| r.id == *id))
            .collect();
        for recipe in &recipes {
            if entry(ui, true, &recipe.preset.name, "") {
                chosen = Some(recipe.id.clone());
            }
        }
        if recipes.is_empty() {
            ui.weak(s.nothing_recent);
        }
    });
    if let Some(id) = chosen {
        app.use_recipe(&id);
    }
    let mut chosen = None;
    ui.menu_button(s.recent_rules, |ui| {
        for rules in app.book.recent_rules() {
            let words = in_words(app, rules);
            let mut label: String = words.chars().take(SHOWN).collect();
            if label.len() < words.len() {
                label.push('…');
            }
            if ui.button(label).on_hover_text(words).clicked() {
                chosen = Some(rules.clone());
                ui.close();
            }
        }
        if app.book.recent_rules().is_empty() {
            ui.weak(s.nothing_recent);
        }
    });
    if let Some(rules) = chosen {
        app.use_rules(rules, s.rules_loaded.to_string());
    }
}

fn recipes_menu(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let s = app.text();
    let mut chosen = None;
    let used = !configured(&app.rules).is_empty();
    ui.menu_button(s.recipes, |ui| {
        let height = (ui.ctx().content_rect().height() - 240.0).max(160.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                // Favourites first, then the rest in the user's order.
                for favourite in [true, false] {
                    let mut any = false;
                    for recipe in app.recipes.iter().filter(|r| r.favourite == favourite) {
                        any = true;
                        if entry(ui, true, &recipe.preset.name, "") {
                            chosen = Some(recipe.id.clone());
                        }
                    }
                    if favourite && any {
                        ui.separator();
                    }
                }
            });
        ui.separator();
        recent(app, ui);
        ui.separator();
        if entry(ui, true, s.recipes_manage, "") {
            app.dialog = Some(Dialog::Recipes);
        }
        if entry(ui, used, s.recipe_save, "") {
            app.dialog = Some(Dialog::SaveRecipe(RecipeForm {
                rules: configured(&app.rules),
                ..RecipeForm::default()
            }));
        }
        if entry(ui, true, s.recipe_import, "") {
            actions.push(Action::ImportRecipes);
        }
        if entry(ui, used, s.recipe_export_rules, "") {
            actions.push(Action::ExportRules);
        }
    });
    if let Some(id) = chosen {
        app.use_recipe(&id);
    }
}

fn history_menu(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let idle = app.busy.is_none();
    ui.menu_button(s.menu_history, |ui| {
        if entry(ui, idle, s.history, "") {
            app.open_history();
        }
        if entry(ui, app.can_undo(), s.undo_last, "Ctrl+Z") {
            app.undo_last();
        }
    });
}

fn help_menu(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    ui.menu_button(s.menu_help, |ui| {
        if entry(ui, app.busy.is_none(), s.help, "F1") {
            app.dialog = Some(Dialog::Help);
        }
        if entry(ui, app.busy.is_none(), s.search, "Ctrl+P") {
            app.dialog = Some(Dialog::Search {
                text: String::new(),
                chosen: 0,
            });
        }
    });
}
