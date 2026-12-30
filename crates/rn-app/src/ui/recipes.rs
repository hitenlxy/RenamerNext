//! Recipes: the list to manage them, saving and editing one, and filling in
//! what a recipe asks for.

use egui::{Align, Button, Label, Layout, RichText, TextEdit, Ui};

use crate::app::{Action, App, Dialog, RecipeForm};
use crate::cards::configured;
use crate::describe::rule_text;
use crate::theme;
use crate::ui::dialogs::modal;
use crate::ui::icons;

/// What was chosen for one recipe of the list.
enum Chosen {
    Apply,
    Favourite,
    Copy,
    Edit,
    Export,
    Move(isize),
    Remove,
}

pub(super) fn manage(
    app: &mut App,
    ctx: &egui::Context,
    actions: &mut Vec<Action>,
) -> Option<Dialog> {
    let s = app.text();
    let mut chosen = None;
    let mut close = false;
    let mut save = false;
    let can_save = !configured(&app.rules).is_empty();
    let own = app.recipes.iter().any(|r| !r.built_in);
    let dismissed = modal(ctx, 760.0, |ui| {
        ui.heading(s.recipes_title);
        ui.weak(s.recipes_note);
        ui.separator();
        let height = (ctx.content_rect().height() - 220.0).max(140.0);
        ui.spacing_mut().scroll.floating_allocated_width = 9.0;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let count = app.recipes.len();
                for (i, recipe) in app.recipes.iter().enumerate() {
                    ui.push_id(&recipe.id, |ui| {
                        if let Some(what) = row(app, ui, recipe, i, count) {
                            chosen = Some((i, what));
                        }
                    });
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            save = ui
                .add_enabled(can_save, Button::new(s.recipe_save))
                .clicked();
            if ui.button(s.recipe_import).clicked() {
                actions.push(Action::ImportRecipes);
            }
            if ui
                .add_enabled(own, Button::new(s.recipe_export_all))
                .clicked()
            {
                actions.push(Action::ExportRecipes(None));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(s.close).clicked();
            });
        });
    });
    if let Some((i, what)) = chosen {
        let recipe = app.recipes[i].clone();
        match what {
            Chosen::Apply => {
                app.use_recipe(&recipe.id);
                return None;
            }
            Chosen::Favourite => app.toggle_favourite(&recipe.id),
            Chosen::Copy => app.copy_recipe(&recipe),
            Chosen::Edit => {
                return Some(Dialog::SaveRecipe(RecipeForm {
                    original: Some(recipe.preset.name.clone()),
                    name: recipe.preset.name.clone(),
                    description: recipe.preset.description.clone(),
                    rules: recipe.preset.rules.clone(),
                    from_manager: true,
                    ..RecipeForm::default()
                }));
            }
            Chosen::Export => actions.push(Action::ExportRecipes(Some(recipe.id))),
            Chosen::Move(by) => app.move_recipe(i, by),
            Chosen::Remove => app.remove_recipe(&recipe),
        }
    }
    if save {
        return Some(Dialog::SaveRecipe(RecipeForm {
            rules: configured(&app.rules),
            from_manager: true,
            ..RecipeForm::default()
        }));
    }
    (!close && !dismissed).then_some(Dialog::Recipes)
}

fn row(
    app: &App,
    ui: &mut Ui,
    recipe: &rn_config::Recipe,
    at: usize,
    count: usize,
) -> Option<Chosen> {
    let s = app.text();
    let name = &recipe.preset.name;
    let mut chosen = None;
    theme::card(ui, false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let star = if recipe.favourite { "★" } else { "☆" };
            let mut text = RichText::new(star);
            if recipe.favourite {
                text = text.color(ui.visuals().warn_fg_color);
            }
            let button = ui.add(Button::new(text).small());
            icons::name(&button, true, &format!("{}: {name}", s.recipe_favourite));
            if button.on_hover_text(s.recipe_favourite).clicked() {
                chosen = Some(Chosen::Favourite);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let mut small = |enabled, shown: &str, label: &str| {
                    let button = ui.add_enabled(enabled, Button::new(shown).small());
                    icons::name(&button, enabled, &format!("{label}: {name}"));
                    button.on_hover_text(label).clicked()
                };
                if small(!recipe.built_in, "✖", s.recipe_remove) {
                    chosen = Some(Chosen::Remove);
                }
                if small(at + 1 < count, "⏷", s.move_down) {
                    chosen = Some(Chosen::Move(1));
                }
                if small(at > 0, "⏶", s.move_up) {
                    chosen = Some(Chosen::Move(-1));
                }
                if small(true, s.recipe_export, s.recipe_export) {
                    chosen = Some(Chosen::Export);
                }
                if small(!recipe.built_in, s.recipe_edit, s.recipe_edit) {
                    chosen = Some(Chosen::Edit);
                }
                if small(true, s.recipe_copy, s.recipe_copy) {
                    chosen = Some(Chosen::Copy);
                }
                if small(true, s.recipe_apply, s.recipe_apply) {
                    chosen = Some(Chosen::Apply);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if recipe.built_in {
                        ui.add(Label::new(RichText::new(name).strong()).truncate());
                        ui.weak(format!("（{}）", s.recipe_built_in));
                    } else {
                        ui.add(Label::new(RichText::new(name).strong()).truncate());
                    }
                });
            });
        });
        let words = if recipe.preset.description.is_empty() {
            in_words(app, &recipe.preset.rules)
        } else {
            recipe.preset.description.clone()
        };
        ui.add(Label::new(RichText::new(words).weak()).truncate());
    });
    chosen
}

/// The rules of a recipe on one line.
pub(super) fn in_words(app: &App, rules: &[rn_core::Rule]) -> String {
    rules
        .iter()
        .filter(|r| r.enabled)
        .map(|r| rule_text(app.language(), r))
        .collect::<Vec<_>>()
        .join("　→　")
}

/// Saves the current rules, or changes a saved recipe.
pub(super) fn save(app: &mut App, ctx: &egui::Context, mut form: RecipeForm) -> Option<Dialog> {
    let s = app.text();
    let mut save = false;
    let mut cancel = false;
    let editing = form.original.is_some();
    let dismissed = modal(ctx, 480.0, |ui| {
        ui.heading(if editing {
            s.recipe_edit_title
        } else {
            s.recipe_save
        });
        ui.horizontal(|ui| {
            let label = ui.label(s.recipe_name);
            let field = ui
                .add(TextEdit::singleline(&mut form.name).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if !std::mem::replace(&mut form.focused, true) {
                field.request_focus();
            }
        });
        let label = ui.label(s.recipe_description);
        ui.add(
            TextEdit::multiline(&mut form.description)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label.id);
        if editing {
            ui.checkbox(&mut form.use_current, s.recipe_use_current);
        } else {
            ui.checkbox(&mut form.overwrite, s.overwrite);
        }
        let current = configured(&app.rules);
        let rules = if form.use_current {
            &current
        } else {
            &form.rules
        };
        egui::ScrollArea::vertical()
            .max_height(140.0)
            .show(ui, |ui| {
                for rule in rules.iter().filter(|r| r.enabled) {
                    ui.weak(format!("• {}", rule_text(app.language(), rule)));
                }
            });
        if rules.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, s.recipe_no_rules);
        }
        if let Some(error) = form.error {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
        let ready = !rules.is_empty();
        ui.horizontal(|ui| {
            save = ui.add_enabled(ready, Button::new(s.save)).clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    let back = form.from_manager.then_some(Dialog::Recipes);
    if save {
        match app.save_recipe(&form) {
            Ok(()) => return back,
            Err(message) => form.error = Some(message),
        }
    }
    if cancel || dismissed {
        return back;
    }
    Some(Dialog::SaveRecipe(form))
}

/// Asks for what a recipe leaves open before its rules are used.
pub(super) fn fill(
    app: &mut App,
    ctx: &egui::Context,
    preset: rn_config::Preset,
    mut values: Vec<(String, String)>,
) -> Option<Dialog> {
    let s = app.text();
    let mut go = false;
    let mut cancel = false;
    let dismissed = modal(ctx, 460.0, |ui| {
        ui.heading(format!("{}：{}", s.fill_title, preset.name));
        ui.weak(&preset.description);
        ui.add_space(4.0);
        let empty = values.iter().all(|(_, value)| value.is_empty());
        for (i, (label, value)) in values.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let label = ui.label(label.as_str());
                let field = ui
                    .add(TextEdit::singleline(value).desired_width(f32::INFINITY))
                    .labelled_by(label.id);
                if i == 0 && empty && ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
            });
        }
        let ready = values.iter().all(|(_, value)| !value.trim().is_empty());
        ui.horizontal(|ui| {
            go = ui.add_enabled(ready, Button::new(s.apply)).clicked();
            cancel = ui.button(s.cancel).clicked();
        });
    });
    if go {
        app.load_filled(&preset, &values);
        return None;
    }
    (!cancel && !dismissed).then_some(Dialog::FillRecipe { preset, values })
}
