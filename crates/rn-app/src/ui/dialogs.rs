//! Modal windows.

use std::sync::atomic::Ordering;

use rn_core::Edit;
use rn_journal::{ProblemKind, Summary};

use crate::app::{Action, App, BusyKind, Dialog, Picked};
use crate::i18n::{issue_text, problem_text, status_text};
use crate::theme;
use crate::ui::format::batch_time;
use crate::ui::{command, guess, recipes, search};

pub(super) fn modal(ctx: &egui::Context, width: f32, content: impl FnOnce(&mut egui::Ui)) -> bool {
    let screen = ctx.content_rect();
    egui::Modal::new(egui::Id::unique("modal"))
        .show(ctx, |ui| {
            ui.set_width(width.min(screen.width() - 60.0));
            ui.set_max_height(screen.height() - 80.0);
            content(ui);
        })
        .should_close()
}

pub(super) fn show(app: &mut App, ctx: &egui::Context, actions: &mut Vec<Action>) {
    if app.busy.is_some() {
        progress(app, ctx);
        return;
    }
    let Some(dialog) = app.dialog.take() else {
        return;
    };
    // Each window returns itself to stay open.
    let next = match dialog {
        Dialog::Confirm(preview) => confirm(app, ctx, preview),
        Dialog::Result(info) => result(app, ctx, info),
        Dialog::History(list) => history(app, ctx, list, actions),
        Dialog::Inspect {
            journal,
            force,
            created_ms,
            report,
        } => inspect(app, ctx, journal, force, created_ms, report),
        Dialog::Recovery(list) => recovery(app, ctx, list),
        Dialog::Recipes => recipes::manage(app, ctx, actions),
        Dialog::SaveRecipe(form) => recipes::save(app, ctx, form),
        Dialog::FillRecipe { preset, values } => recipes::fill(app, ctx, preset, values),
        Dialog::Help => help(app, ctx),
        Dialog::Command(form) => command::show(app, ctx, form),
        Dialog::Guess { result, chosen } => guess::show(app, ctx, result, chosen),
        Dialog::Search { text, chosen } => search::show(app, ctx, text, chosen, actions),
        Dialog::ReplacePicked { picked, with } => replace_picked(app, ctx, picked, with),
    };
    // A button may already have opened another window.
    if app.dialog.is_none() && app.busy.is_none() {
        app.dialog = next;
    }
}

fn progress(app: &mut App, ctx: &egui::Context) {
    let s = app.text();
    let Some(busy) = &app.busy else { return };
    let (title, can_cancel) = match busy.kind {
        BusyKind::Scan => (s.scanning, true),
        BusyKind::Check => (s.checking, false),
        BusyKind::Rename => (s.renaming, true),
        BusyKind::Restore => (s.restoring, false),
    };
    let (done, total) = (busy.done, busy.total);
    modal(ctx, 420.0, |ui| {
        ui.heading(title);
        if total > 0 {
            let fraction = done as f32 / total as f32;
            ui.add(egui::ProgressBar::new(fraction).text(format!("{done} / {total}")));
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                if done > 0 {
                    ui.label(format!("{} {done}", s.total));
                }
            });
        }
        if can_cancel {
            if busy.kind == BusyKind::Rename {
                ui.weak(s.cancel_hint);
            }
            if ui.button(s.cancel).clicked() {
                app.worker.cancel.store(true, Ordering::Relaxed);
            }
        }
    });
}

fn confirm(
    app: &mut App,
    ctx: &egui::Context,
    preview: Box<crate::engine::Preview>,
) -> Option<Dialog> {
    let s = app.text();
    let language = app.language();
    let changed: Vec<_> = preview
        .plan
        .entries
        .iter()
        .filter(|e| e.changed())
        .collect();
    let mut go = false;
    let mut cancel = false;
    let dismissed = modal(ctx, 760.0, |ui| {
        ui.heading(s.confirm_title);
        ui.label(s.confirm_note);
        ui.horizontal(|ui| {
            ui.strong(format!("{} {}", s.will_change, changed.len()));
            if preview.plan.warnings() > 0 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("{} {}", s.warnings, preview.plan.warnings()),
                );
            }
        });
        ui.separator();
        let height = ui.text_style_height(&egui::TextStyle::Body) * 2.0 + 6.0;
        let list_height = (ctx.content_rect().height() - 280.0).max(120.0);
        egui::ScrollArea::vertical()
            .max_height(list_height)
            .auto_shrink([false, true])
            .show_rows(ui, height, changed.len(), |ui, range| {
                for entry in &changed[range] {
                    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                        let names = theme::before_after(ui, &entry.item.name, &entry.new_name);
                        ui.add(egui::Label::new(names).truncate());
                        let mut detail = entry.item.parent().display().to_string();
                        for issue in &entry.issues {
                            detail.push_str("　• ");
                            detail.push_str(&issue_text(language, issue));
                        }
                        ui.add(egui::Label::new(egui::RichText::new(detail).weak()).truncate());
                    });
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            go = ui
                .button(egui::RichText::new(s.confirm_button).strong())
                .clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go {
        if let Some(requests) = preview.plan.requests() {
            app.execute(requests);
        }
        return None;
    }
    (!cancel && !dismissed).then_some(Dialog::Confirm(preview))
}

fn result(app: &mut App, ctx: &egui::Context, info: crate::app::ResultInfo) -> Option<Dialog> {
    let s = app.text();
    let mut close = false;
    let mut undo = false;
    let dismissed = modal(ctx, 560.0, |ui| {
        ui.heading(&info.headline);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for line in &info.lines {
                    ui.label(line);
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            close = ui.button(s.close).clicked();
            if info.undo.is_some() {
                undo = ui.button(s.undo_this).clicked();
            }
        });
    });
    if undo && let Some(journal) = &info.undo {
        app.inspect(journal.clone(), false);
    }
    (!close && !dismissed).then_some(Dialog::Result(info))
}

fn summary_line(app: &App, ui: &mut egui::Ui, item: &Summary) {
    let s = app.text();
    ui.horizontal(|ui| {
        ui.strong(batch_time(item.created_ms));
        ui.label(format!("{} {}", s.history_items, item.count));
        ui.label(status_text(app.language(), item.status));
        if item.in_use {
            ui.weak(s.in_use);
        }
    });
    if let Some((folder, old, new)) = &item.example {
        ui.add(egui::Label::new(format!("{old}  →  {new}")).truncate());
        ui.add(egui::Label::new(egui::RichText::new(folder).weak()).truncate());
    }
}

fn history(
    app: &mut App,
    ctx: &egui::Context,
    list: Vec<Summary>,
    actions: &mut Vec<Action>,
) -> Option<Dialog> {
    let s = app.text();
    let mut close = false;
    let mut undo = None;
    let dismissed = modal(ctx, 680.0, |ui| {
        ui.heading(s.history_title);
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!(
                    "{} {}",
                    s.open_log_folder,
                    app.data.join("journals").display()
                ))
                .weak(),
            )
            .wrap(),
        );
        ui.separator();
        if list.is_empty() {
            ui.weak(s.history_empty);
        }
        let height = (ctx.content_rect().height() - 260.0).max(120.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                for (i, item) in list.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        summary_line(app, ui, item);
                        ui.horizontal(|ui| {
                            let can = item.status.can_restore() && !item.in_use;
                            if ui.add_enabled(can, egui::Button::new(s.undo)).clicked() {
                                undo = Some(item.path.clone());
                            }
                            if ui.button(s.export_log).clicked() {
                                actions.push(Action::ExportLog(item.path.clone()));
                            }
                        });
                        ui.separator();
                    });
                }
            });
        close = ui.button(s.close).clicked();
    });
    if let Some(journal) = undo {
        app.inspect(journal, false);
    }
    (!close && !dismissed).then_some(Dialog::History(list))
}

fn inspect(
    app: &mut App,
    ctx: &egui::Context,
    journal: std::path::PathBuf,
    mut force: bool,
    created_ms: u64,
    report: rn_journal::RestoreReport,
) -> Option<Dialog> {
    let s = app.text();
    let language = app.language();
    let mut go = false;
    let mut cancel = false;
    let was_forced = force;
    let offer_force = force
        || report
            .problems
            .iter()
            .any(|p| p.kind == ProblemKind::Replaced);
    let dismissed = modal(ctx, 760.0, |ui| {
        ui.heading(s.inspect_title);
        // The undo button does not say which batch it means; this does.
        ui.label(format!("{} {}", s.batch_time, batch_time(created_ms)));
        ui.label(format!("{} {}", s.can_restore, report.restored));
        if report.already_original > 0 {
            ui.label(format!(
                "{} {}",
                s.already_original, report.already_original
            ));
        }
        if !report.problems.is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("{} {}", s.cannot_restore, report.problems.len()),
            );
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for p in &report.problems {
                        ui.label(format!(
                            "{}：{}",
                            p.path.display(),
                            problem_text(language, &p.kind)
                        ));
                    }
                });
        }
        if !report.planned.is_empty() {
            ui.separator();
            let height = ui.text_style_height(&egui::TextStyle::Body) * 2.0 + 6.0;
            let list_height = (ctx.content_rect().height() - 360.0).max(100.0);
            egui::ScrollArea::vertical()
                .id_salt("restore-plan")
                .max_height(list_height)
                .auto_shrink([false, true])
                .show_rows(ui, height, report.planned.len(), |ui, range| {
                    for (path, original) in &report.planned[range] {
                        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                            let current = path.file_name().unwrap_or_default().to_string_lossy();
                            ui.add(
                                egui::Label::new(format!("{current}  →  {original}")).truncate(),
                            );
                            let folder = path.parent().unwrap_or(path).display().to_string();
                            ui.add(egui::Label::new(egui::RichText::new(folder).weak()).truncate());
                        });
                    }
                });
        }
        if offer_force {
            ui.checkbox(&mut force, s.restore_force);
        }
        ui.separator();
        ui.horizontal(|ui| {
            go = ui
                .add_enabled(report.restored > 0, egui::Button::new(s.restore_button))
                .clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go {
        app.restore(journal, force);
        return None;
    }
    if force != was_forced {
        app.inspect(journal.clone(), force);
    }
    (!cancel && !dismissed).then_some(Dialog::Inspect {
        journal,
        force,
        created_ms,
        report,
    })
}

fn recovery(app: &mut App, ctx: &egui::Context, list: Vec<Summary>) -> Option<Dialog> {
    let s = app.text();
    let mut later = false;
    let mut chosen = None;
    modal(ctx, 640.0, |ui| {
        ui.heading(s.recovery_title);
        ui.label(s.recovery_note);
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                for (i, item) in list.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        summary_line(app, ui, item);
                        if ui.button(s.recover).clicked() {
                            chosen = Some(item.path.clone());
                        }
                        ui.separator();
                    });
                }
            });
        later = ui.button(s.later).clicked();
    });
    if let Some(journal) = chosen {
        app.inspect(journal, false);
    }
    (!later).then_some(Dialog::Recovery(list))
}

fn help(app: &App, ctx: &egui::Context) -> Option<Dialog> {
    let s = app.text();
    let mut close = false;
    let dismissed = modal(ctx, 660.0, |ui| {
        ui.heading(s.help_title);
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 200.0).max(120.0))
            .show(ui, |ui| {
                for text in [
                    s.help_steps,
                    s.help_modes,
                    s.help_command,
                    s.help_manual,
                    s.help_blocks,
                    s.help_recipes,
                    s.help_pick,
                    s.help_keys,
                ] {
                    let (title, body) = text.split_once('\n').unwrap_or((text, ""));
                    ui.strong(title);
                    ui.label(body);
                    ui.add_space(6.0);
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            close = ui.button(s.close).clicked();
            ui.weak(concat!("Renamer Next ", env!("CARGO_PKG_VERSION")));
        });
    });
    (!close && !dismissed).then_some(Dialog::Help)
}

fn replace_picked(
    app: &mut App,
    ctx: &egui::Context,
    picked: Picked,
    mut with: String,
) -> Option<Dialog> {
    let s = app.text();
    let mut go = false;
    let mut cancel = false;
    let dismissed = modal(ctx, 420.0, |ui| {
        ui.heading(s.pick_replace);
        ui.horizontal(|ui| {
            ui.label(s.find);
            ui.add(egui::Label::new(egui::RichText::new(picked.text()).strong()).truncate());
        });
        ui.horizontal(|ui| {
            let label = ui.label(s.replace_with);
            let field = ui
                .add(egui::TextEdit::singleline(&mut with).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if ui.memory(|m| m.focused().is_none()) && !field.lost_focus() {
                field.request_focus();
            }
            go = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        ui.horizontal(|ui| {
            go |= ui.button(s.apply).clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go {
        app.apply_pick(&picked, &Edit::ReplaceWith(with));
        return None;
    }
    (!cancel && !dismissed).then_some(Dialog::ReplacePicked { picked, with })
}
