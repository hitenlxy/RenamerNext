//! Drawing the window: menu and path bar on top, the folder tree on the left,
//! the list in the middle, the rules on the right and the actions below.

mod blocks;
mod command;
mod dialogs;
mod format;
mod guess;
mod icons;
mod menu;
mod pathbar;
mod recipes;
mod rules;
mod search;
mod smart;
mod statusbar;
mod table;
mod tree;

use egui::{Key, Modifiers};
use rn_config::{Mode, Settings};

use crate::app::{Action, App, BusyKind, Dialog};

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.drain_events();
        let ctx = ui.ctx().clone();
        self.guard_close(&ctx);
        self.accept_drops(&ctx);
        let mut actions: Vec<Action> = Vec::new();
        self.shortcuts(&ctx, &mut actions);

        egui::Panel::top("menu").show(ui, |ui| menu::show(self, ui, &mut actions));
        egui::Panel::top("path").show(ui, |ui| pathbar::show(self, ui, &mut actions));
        egui::Panel::bottom("status").show(ui, |ui| statusbar::show(self, ui));
        if self.settings.show_browser {
            let panel = egui::Panel::left("tree")
                .resizable(true)
                .default_size(self.settings.tree_width)
                .size_range(150.0..=440.0)
                .show(ui, |ui| tree::show(self, ui));
            let width = panel.response.rect.width();
            self.keep_width(&ctx, width, |s| &mut s.tree_width);
        }
        let panel = egui::Panel::right("rules")
            .resizable(true)
            .default_size(self.settings.rules_width)
            .size_range(280.0..=460.0)
            .show(ui, |ui| match self.mode() {
                Mode::Smart => smart::show(self, ui),
                Mode::Classic => rules::classic(self, ui),
                Mode::Advanced => rules::advanced(self, ui, &mut actions),
            });
        let width = panel.response.rect.width();
        self.keep_width(&ctx, width, |s| &mut s.rules_width);
        if self.settings.show_blocks {
            egui::Panel::top("blocks").show(ui, |ui| blocks::show(self, ui));
        }
        egui::CentralPanel::default()
            .frame(crate::theme::list_frame(ui))
            .show(ui, |ui| {
                guess::bar(self, ui);
                table::show(self, ui);
            });
        dialogs::show(self, &ctx, &mut actions);

        for action in actions {
            self.perform(action, frame);
        }
        self.send_preview();
        self.send_study();
        self.keep_zoom(&ctx);
    }
}

impl App {
    /// Closing in the middle of a batch would leave it half done.
    fn guard_close(&mut self, ctx: &egui::Context) {
        let changing = self
            .busy
            .as_ref()
            .is_some_and(|b| matches!(b.kind, BusyKind::Rename | BusyKind::Restore));
        if changing && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.notice = Some((self.text().close_blocked.to_string(), true));
        }
    }

    /// A single dropped folder is opened; anything else makes the user's own list.
    fn accept_drops(&mut self, ctx: &egui::Context) {
        let paths: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if paths.is_empty() || self.dialog.is_some() || self.busy.is_some() {
            return;
        }
        match paths.as_slice() {
            [one] if one.is_dir() => self.open_folder(one.clone()),
            _ => self.add_paths(paths, false),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if self.busy.is_some() || self.dialog.is_some() {
            return;
        }
        // In a text box Ctrl+Z and Ctrl+A belong to the text.
        let typing = ctx.text_edit_focused();
        let pressed =
            |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(Modifiers::NONE, Key::F5) {
            self.reload();
        }
        if pressed(Modifiers::NONE, Key::F1) {
            self.dialog = Some(Dialog::Help);
        }
        if pressed(Modifiers::ALT, Key::ArrowUp) {
            self.go_up();
        }
        if pressed(Modifiers::COMMAND, Key::L) {
            self.focus_path = true;
        }
        if pressed(Modifiers::COMMAND, Key::F) {
            self.focus_mask = true;
        }
        if pressed(Modifiers::COMMAND, Key::K) {
            self.finish_edit(true);
            search::open_command(self);
        }
        if pressed(Modifiers::COMMAND, Key::P) {
            self.finish_edit(true);
            self.dialog = Some(Dialog::Search {
                text: String::new(),
                chosen: 0,
            });
        }
        if self.editing.is_none() && pressed(Modifiers::NONE, Key::F2) {
            self.edit_current();
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            actions.push(Action::OpenFolder);
        }
        for (key, mode) in [
            (Key::Num1, Mode::Smart),
            (Key::Num2, Mode::Classic),
            (Key::Num3, Mode::Advanced),
        ] {
            if pressed(Modifiers::COMMAND, key) {
                self.set_mode(mode);
            }
        }
        if pressed(Modifiers::COMMAND, Key::B) {
            self.settings.show_blocks = !self.settings.show_blocks;
            self.save_settings();
        }
        if self.picked.is_some() && pressed(Modifiers::NONE, Key::Escape) {
            self.picked = None;
        }
        if pressed(Modifiers::COMMAND, Key::Enter) {
            self.request_rename();
        }
        if !typing {
            // Before Ctrl+Z, which would otherwise take this one too.
            if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
                self.bring_back_rules();
            }
            if pressed(Modifiers::COMMAND, Key::Z) {
                self.undo_last();
            }
            if pressed(Modifiers::COMMAND, Key::A) {
                self.tick_all(true);
            }
        }
    }

    /// Acts on settings that differ from what they were.
    fn settings_changed(&mut self, ctx: &egui::Context, before: &Settings) {
        let now = &self.settings;
        if now == before {
            return;
        }
        let (theme, language) = (now.theme != before.theme, now.language != before.language);
        let listed = |s: &Settings| {
            let kinds = (s.include_files, s.include_folders);
            (kinds, s.include_hidden, s.recursive)
        };
        let list = listed(now) != listed(before);
        if theme {
            crate::theme::apply(ctx, now.theme);
        }
        self.save_settings();
        if list {
            // The list shows a folder: read it again right away.
            self.reload();
        }
        if language {
            self.refresh_recipes();
        }
    }

    /// Remembers the size chosen in the menu or with Ctrl and plus or minus.
    fn keep_zoom(&mut self, ctx: &egui::Context) {
        let zoom = ctx.zoom_factor();
        if (self.settings.zoom - zoom).abs() > 0.001 {
            self.settings.zoom = zoom;
            self.save_settings();
        }
    }

    /// Remembers a panel's width once the user has stopped dragging it.
    fn keep_width(&mut self, ctx: &egui::Context, width: f32, of: fn(&mut Settings) -> &mut f32) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let stored = of(&mut self.settings);
        if (*stored - width).abs() >= 1.0 {
            *stored = width;
            self.save_settings();
        }
    }
}
