//! The path bar and, under it, what to list.

use egui::text::{CCursor, CCursorRange};
use egui::{Align, Button, Key, Layout, RichText, TextEdit, Ui};

use crate::app::{Action, App, Filter};
use crate::ui::menu::entry;
use crate::ui::{icons, search};

pub(super) fn show(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.add_space(2.0);
    location(app, ui, actions);
    what_to_list(app, ui);
    ui.add_space(2.0);
}

fn location(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let s = app.text();
    let idle = app.busy.is_none();
    ui.horizontal(|ui| {
        let has_parent = app.folder.as_deref().is_some_and(|f| f.parent().is_some());
        if icons::up_button(ui, idle && has_parent, s.up).clicked() {
            app.go_up();
        }
        if icons::refresh_button(ui, idle && app.folder.is_some(), s.refresh).clicked() {
            app.reload();
        }
        favourite(app, ui);
        ui.menu_button(s.folder_menu, |ui| folders(app, ui));
        let label = ui.label(s.location);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(idle, egui::Button::new(s.browse)).clicked() {
                actions.push(Action::OpenFolder);
            }
            let go = ui.add_enabled(idle, egui::Button::new(s.go)).clicked();
            let id = egui::Id::unique("location");
            let field = ui
                .add_enabled(
                    idle,
                    TextEdit::singleline(&mut app.path_text)
                        .id(id)
                        .hint_text(s.location_hint)
                        .desired_width(ui.available_width()),
                )
                .labelled_by(label.id);
            if std::mem::take(&mut app.focus_path) {
                field.request_focus();
                let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                let end = CCursor::new(app.path_text.chars().count());
                let all = CCursorRange::two(CCursor::new(0), end);
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), id);
            }
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if go || entered {
                app.enter_path();
            } else if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                app.restore_path_text();
            }
        });
    });
}

/// Marks the listed folder as a favourite, or takes the mark away.
fn favourite(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let folder = app.folder.as_deref();
    let marked = folder.is_some_and(|f| app.settings.is_favourite(f));
    let (star, help) = if marked {
        ("★", s.folder_unfavourite)
    } else {
        ("☆", s.folder_favourite)
    };
    let mut text = RichText::new(star);
    if marked {
        text = text.color(ui.visuals().warn_fg_color);
    }
    let enabled = folder.is_some();
    let button = ui.add_enabled(enabled, Button::new(text));
    icons::name(&button, enabled, help);
    if button.on_hover_text(help).clicked() {
        app.toggle_favourite_folder();
    }
}

/// The favourite and the recent folders, as the content of a menu.
pub(super) fn folders(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let idle = app.busy.is_none();
    let mut open = None;
    for (title, list) in [
        (s.favourite_folders, &app.settings.favourite_folders),
        (s.recent_folders, &app.settings.recent_folders),
    ] {
        ui.weak(title);
        for folder in list {
            let button = ui.add_enabled(idle, Button::new(search::folder_label(folder)));
            if button.on_hover_text(folder.to_string_lossy()).clicked() {
                open = Some(folder.clone());
                ui.close();
            }
        }
        if list.is_empty() {
            ui.weak(format!("　{}", s.no_folders));
        }
        ui.separator();
    }
    let any = !app.settings.recent_folders.is_empty();
    if entry(ui, any, s.clear_recent, "") {
        app.settings.recent_folders.clear();
        app.save_settings();
    }
    if let Some(folder) = open {
        app.open_folder(folder);
    }
}

fn what_to_list(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let idle = app.busy.is_none();
    ui.horizontal_wrapped(|ui| {
        let before = app.settings.clone();
        ui.add_enabled_ui(idle, |ui| {
            ui.checkbox(&mut app.settings.include_files, s.include_files);
            ui.checkbox(&mut app.settings.include_folders, s.include_folders);
        });
        ui.separator();
        let label = ui.label(s.mask_label);
        let mask = ui
            .add(
                TextEdit::singleline(&mut app.mask)
                    .hint_text(s.mask_hint)
                    .desired_width(230.0),
            )
            .labelled_by(label.id);
        if std::mem::take(&mut app.focus_mask) {
            mask.request_focus();
        }
        let enabled = !app.mask.is_empty();
        let button = ui.add_enabled(enabled, egui::Button::new("✖").small());
        icons::name(&button, enabled, s.clear_mask);
        let clear = button.on_hover_text(s.clear_mask).clicked();
        if clear {
            app.mask.clear();
        }
        if mask.changed() || clear {
            app.apply_mask();
        }
        ui.separator();
        ui.add_enabled_ui(idle, |ui| {
            ui.checkbox(&mut app.settings.recursive, s.recursive);
            ui.checkbox(&mut app.settings.include_hidden, s.include_hidden);
        });
        ui.separator();
        let name = |f| match f {
            Filter::All => s.filter_all,
            Filter::Changed => s.filter_changed,
            Filter::Errors => s.filter_errors,
            Filter::Warnings => s.filter_warnings,
        };
        let label = ui.label(s.filter_label);
        egui::ComboBox::from_id_salt("view-filter")
            .selected_text(name(app.filter))
            .show_ui(ui, |ui| {
                for f in [
                    Filter::All,
                    Filter::Changed,
                    Filter::Errors,
                    Filter::Warnings,
                ] {
                    ui.selectable_value(&mut app.filter, f, name(f));
                }
            })
            .response
            .labelled_by(label.id);
        app.settings_changed(ui.ctx(), &before);
    });
}
