//! The bar at the bottom: what is ticked, what will happen, rename and undo.

use egui::{Align, Button, Color32, Layout, RichText, Ui, vec2};

use crate::app::{App, Filter};
use crate::i18n::ticked_text;
use crate::theme::ACCENT;

const BUTTON_HEIGHT: f32 = 28.0;

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            buttons(app, ui);
            ui.add_space(8.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| counts(app, ui));
        });
    });
    ui.add_space(4.0);
}

fn buttons(app: &mut App, ui: &mut Ui) {
    let s = app.text();

    let can = app.can_rename();
    let mut text = RichText::new(s.rename).strong();
    if can {
        text = text.color(Color32::WHITE);
    }
    let mut rename = Button::new(text).min_size(vec2(128.0, BUTTON_HEIGHT));
    if can {
        rename = rename.fill(ACCENT);
    }
    let mut response = ui.add_enabled(can, rename);
    if app.preview.as_ref().is_some_and(|p| p.plan.errors() > 0) {
        response = response.on_disabled_hover_text(s.fix_errors);
    }
    if response.clicked() {
        app.request_rename();
    }

    let undo = Button::new(s.undo).min_size(vec2(96.0, BUTTON_HEIGHT));
    if ui
        .add_enabled(app.can_undo(), undo)
        .on_hover_text(s.undo_last)
        .clicked()
    {
        app.undo_last();
    }
}

fn counts(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let total = app.rows.iter().filter(|r| r.matches).count();
    let ticked = app.rows.iter().filter(|r| r.included()).count();
    ui.label(ticked_text(app.language(), ticked, total));

    let mut filter = None;
    if let Some(preview) = &app.preview {
        ui.separator();
        ui.label(format!("{} {}", s.will_change, preview.plan.changes()));
        let visuals = ui.visuals();
        let (error, warning) = (visuals.error_fg_color, visuals.warn_fg_color);
        for (count, label, colour, only, help) in [
            (
                preview.plan.errors(),
                s.errors,
                error,
                Filter::Errors,
                s.filter_errors,
            ),
            (
                preview.plan.warnings(),
                s.warnings,
                warning,
                Filter::Warnings,
                s.filter_warnings,
            ),
        ] {
            if count > 0 {
                let text = RichText::new(format!("{label} {count}")).color(colour);
                if ui.link(text).on_hover_text(help).clicked() {
                    // A second click shows everything again.
                    filter = Some(if app.filter == only {
                        Filter::All
                    } else {
                        only
                    });
                }
            }
        }
        if preview.csv_unused > 0 {
            ui.label(format!("{} {}", s.csv_unused, preview.csv_unused));
        }
    }
    if let Some(filter) = filter {
        app.filter = filter;
    }
    if let Some(picked) = &app.picked {
        ui.separator();
        let text = format!("{}「{}」：{}", s.pick_selected, picked.text(), s.pick_hint);
        ui.add(egui::Label::new(text).truncate());
        return;
    }
    if let Some((message, is_error)) = &app.notice {
        ui.separator();
        let colour = if *is_error {
            ui.visuals().warn_fg_color
        } else {
            ui.visuals().weak_text_color()
        };
        ui.add(egui::Label::new(RichText::new(message).color(colour)).truncate());
    }
}
