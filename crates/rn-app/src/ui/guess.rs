//! Names typed by hand and the rules that may be behind them.

use egui::{Button, Label, RichText, Ui};

use crate::app::{App, Dialog};
use crate::engine::Guesses;
use crate::i18n::{guess_text, manual_text};
use crate::theme;
use crate::ui::dialogs::modal;
use crate::ui::icons;
use crate::ui::recipes::in_words;

/// Above the list for as long as there are names typed by hand.
pub(super) fn bar(app: &mut App, ui: &mut Ui) {
    if app.manual.is_empty() {
        return;
    }
    let s = app.text();
    let idle = app.busy.is_none();
    let mut guess = false;
    let mut clear = false;
    ui.horizontal(|ui| {
        icons::pencil(ui, s.manual_mark);
        ui.label(manual_text(app.language(), app.manual.len()));
        guess = ui.add_enabled(idle, Button::new(s.guess)).clicked();
        clear = ui.add_enabled(idle, Button::new(s.manual_clear)).clicked();
    });
    ui.add_space(2.0);
    if guess {
        app.request_guess();
    }
    if clear {
        app.clear_names();
    }
}

pub(super) fn show(
    app: &mut App,
    ctx: &egui::Context,
    result: Option<Guesses>,
    mut chosen: usize,
) -> Option<Dialog> {
    let s = app.text();
    let language = app.language();
    let mut go = false;
    let mut cancel = false;
    let dismissed = modal(ctx, 740.0, |ui| {
        ui.heading(s.guess_title);
        let Some(result) = &result else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(s.guess_working);
            });
            cancel = ui.button(s.cancel).clicked();
            return;
        };
        if result.found.is_empty() {
            ui.label(s.guess_none);
            cancel = ui.button(s.close).clicked();
            return;
        }
        ui.label(s.guess_note);
        ui.separator();
        let height = (ctx.content_rect().height() - 250.0).max(140.0);
        ui.spacing_mut().scroll.floating_allocated_width = 9.0;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, guess) in result.found.iter().enumerate() {
                    theme::card(ui, i == chosen).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let words = RichText::new(in_words(app, &guess.rules)).strong();
                        ui.radio_value(&mut chosen, i, words);
                        ui.indent(i, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let (compared, listed) = (result.compared, result.listed);
                            ui.weak(guess_text(language, guess.changes, compared, listed));
                            if guess.clashes > 0 {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("{} {}", s.guess_clashes, guess.clashes),
                                );
                            }
                            for (old, new) in &guess.others {
                                let names = theme::before_after(ui, old, new);
                                ui.add(Label::new(names).truncate());
                            }
                            if guess.others.is_empty() {
                                ui.weak(s.guess_no_others);
                            }
                        });
                    });
                }
            });
        ui.separator();
        ui.weak(s.guess_more);
        ui.horizontal(|ui| {
            go = ui.button(s.guess_apply).clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go && let Some(guess) = result.as_ref().and_then(|r| r.found.get(chosen)) {
        let rules = guess.rules.clone();
        app.use_guess(rules);
        return None;
    }
    if cancel || dismissed {
        app.stop_guessing();
        return None;
    }
    Some(Dialog::Guess { result, chosen })
}
