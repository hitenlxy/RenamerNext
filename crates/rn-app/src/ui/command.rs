//! Instructions in everyday Chinese: what was typed, the rules read from it and
//! whatever has to be cleared up first.

use egui::{Button, CollapsingHeader, Label, RichText, TextEdit, Ui};
use rn_core::{Meaning, Rule, read_command};

use crate::app::{App, CommandForm, Dialog, ReadClause};
use crate::cards::configured;
use crate::describe::{question_text, rule_text, unsupported_text};
use crate::theme;
use crate::ui::dialogs::modal;
use crate::ui::format::today;
use crate::ui::icons;

/// The rules decided on so far. `None` while a question is open.
fn decided(form: &CommandForm) -> Option<Vec<Rule>> {
    let mut rules = Vec::new();
    for read in form.clauses.iter().filter(|r| r.on) {
        match &read.clause.meaning {
            Meaning::Rules(more) => rules.extend(more.iter().cloned()),
            Meaning::Choice(_, options) => rules.extend(options.get(read.answer?)?.iter().cloned()),
            _ => {}
        }
    }
    Some(rules)
}

/// Whether something was not understood.
fn is_partial(form: &CommandForm) -> bool {
    form.clauses.iter().any(|r| match r.clause.meaning {
        Meaning::Unknown | Meaning::Unsupported(_) => true,
        _ => r.clause.left_over.is_some(),
    })
}

fn reread(form: &mut CommandForm) {
    if form.text == form.read {
        return;
    }
    form.read.clone_from(&form.text);
    let mut before = std::mem::take(&mut form.clauses);
    form.clauses = read_command(&form.text, &today())
        .into_iter()
        .map(|clause| {
            // An answer stays while other parts of the text are edited.
            let same = before.iter().position(|b| b.clause == clause);
            match same {
                Some(at) => before.swap_remove(at),
                // What was understood only in part is left for the user to
                // tick.
                None => ReadClause {
                    on: clause.left_over.is_none(),
                    clause,
                    answer: None,
                },
            }
        })
        .collect();
}

pub(super) fn show(app: &mut App, ctx: &egui::Context, mut form: CommandForm) -> Option<Dialog> {
    let s = app.text();
    let mut go = false;
    let mut cancel = false;
    reread(&mut form);
    let accept = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
    let accept = ctx.input_mut(|i| i.consume_shortcut(&accept));
    let has_rules = !configured(&app.rules).is_empty();
    let mut rules = None;
    let dismissed = modal(ctx, 680.0, |ui| {
        ui.heading(s.command_title);
        let field = ui.add(
            TextEdit::multiline(&mut form.text)
                .hint_text(s.command_hint)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        field.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::MultilineTextInput,
                true,
                s.command_title,
            )
        });
        if !std::mem::replace(&mut form.focused, true) {
            field.request_focus();
        }
        reread(&mut form);
        ui.weak(s.command_note);
        ui.separator();
        ui.strong(s.command_steps);
        let height = (ctx.content_rect().height() - 330.0).max(110.0);
        ui.spacing_mut().scroll.floating_allocated_width = 9.0;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if form.clauses.is_empty() {
                    ui.weak(s.command_empty);
                }
                for (i, read) in form.clauses.iter_mut().enumerate() {
                    ui.push_id(i, |ui| clause(app, ui, i + 1, read));
                }
            });
        ui.separator();
        rules = decided(&form);
        if has_rules {
            ui.horizontal(|ui| {
                ui.radio_value(&mut form.add, false, s.command_replace);
                ui.radio_value(&mut form.add, true, s.command_add);
            });
        }
        let partial = is_partial(&form);
        if rules.is_none() {
            ui.colored_label(ui.visuals().warn_fg_color, s.command_choose);
        } else if partial && !form.clauses.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, s.command_partial);
        }
        ui.horizontal(|ui| {
            let ready = rules.as_ref().is_some_and(|r| !r.is_empty());
            let label = if partial {
                s.command_apply_partial
            } else {
                s.command_apply
            };
            let apply = Button::new(label).shortcut_text("Ctrl+Enter");
            let apply = ui.add_enabled(ready, apply);
            icons::name(&apply, ready, label);
            go = apply.clicked() || (accept && ready);
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go && let Some(rules) = rules {
        app.use_command(rules, form.add && has_rules);
        return None;
    }
    (!cancel && !dismissed).then_some(Dialog::Command(form))
}

fn clause(app: &App, ui: &mut Ui, number: usize, read: &mut ReadClause) {
    let s = app.text();
    let language = app.language();
    let warn = ui.visuals().warn_fg_color;
    let in_words = |rules: &[Rule]| -> String {
        let words: Vec<String> = rules.iter().map(|r| rule_text(language, r)).collect();
        words.join("；")
    };
    theme::card(ui, false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let quoted = RichText::new(format!("{} {}", s.command_source, read.clause.text)).weak();
        match &read.clause.meaning {
            Meaning::Rules(rules) => {
                let text = format!("{number}. {}", in_words(rules));
                ui.checkbox(&mut read.on, text);
                ui.add(Label::new(quoted).truncate());
            }
            Meaning::Choice(question, options) => {
                let text = format!("{number}. {}", question_text(language, *question));
                ui.checkbox(&mut read.on, RichText::new(text).color(warn));
                ui.add(Label::new(quoted).truncate());
                ui.indent("options", |ui| {
                    for (i, rules) in options.iter().enumerate() {
                        let chosen = read.answer == Some(i);
                        if ui.radio(chosen, in_words(rules)).clicked() {
                            read.answer = Some(i);
                            read.on = true;
                        }
                    }
                });
            }
            Meaning::Nothing => {
                ui.weak(format!("{number}. {}", s.command_nothing));
                ui.add(Label::new(quoted).truncate());
            }
            Meaning::Unknown => {
                ui.colored_label(warn, format!("{number}. {}", s.command_unknown));
                ui.add(Label::new(quoted).truncate());
            }
            Meaning::Unsupported(reason) => {
                let text = format!("{number}. {}", unsupported_text(language, *reason));
                ui.colored_label(warn, text);
                ui.add(Label::new(quoted).truncate());
            }
        }
        if let Some(left) = &read.clause.left_over {
            ui.colored_label(warn, format!("{} {left}", s.command_left));
        }
    });
}

/// The field in the smart mode. Reading an instruction opens the window with
/// what was understood.
pub(super) fn field(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let mut read = false;
    // It reads Chinese only, so there is less use for it in English.
    let chinese = app.language() == rn_config::Language::ZhTw;
    theme::card(ui, false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        CollapsingHeader::new(RichText::new(s.command_title).strong())
            .id_salt("command")
            .default_open(chinese)
            .show_unindented(ui, |ui| {
                ui.horizontal(|ui| {
                    let layout = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(layout, |ui| {
                        read = ui.button(s.command_read).clicked();
                        let field = ui.add(
                            TextEdit::singleline(&mut app.command_text)
                                .hint_text(s.command_hint)
                                .desired_width(f32::INFINITY),
                        );
                        field.widget_info(|| {
                            let role = egui::accesskit::Role::TextInput;
                            egui::WidgetInfo::labeled(role, true, s.command_title)
                        });
                        let field = field.on_hover_text(s.command_note);
                        read |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });
                });
            });
    });
    if read {
        app.dialog = Some(Dialog::Command(CommandForm::new(&app.command_text)));
        app.command_text.clear();
    }
}
