//! The smart mode: what the names have in common, one-click tools and the steps
//! chosen so far. Every one of them is an ordinary rule in the shared list.

use egui::{Align, Layout, RichText, Ui, vec2};
use rn_core::{
    Action as RuleAction, CaseMode, ChineseVariant, ExtensionMode, NormalForm, Rule, WidthOptions,
};

use crate::app::{App, Dialog};
use crate::cards::{self, Card};
use crate::describe::{finding_text, note_text, rule_text};
use crate::i18n::Strings;
use crate::theme;
use crate::ui::{command, icons, rules};

/// Room for five steps; more of them scroll.
const STEPS_HEIGHT: f32 = 118.0;

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.heading(s.smart_title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(s.reset_rules).clicked() {
                app.reset_rules();
            }
        });
    });
    if app.csv.is_some() {
        ui.colored_label(ui.visuals().warn_fg_color, s.csv_active);
    }
    ui.separator();
    // Below the scrolling part, so that choosing one thing does not move the next.
    egui::Panel::bottom("steps")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 4)))
        .show_separator_line(false)
        .show(ui, |ui| steps(app, ui));
    theme::panel_scroll(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        command::field(app, ui);
        suggestions(app, ui);
        recipes(app, ui);
        tools(app, ui);
        rules::cards(
            app,
            ui,
            s.smart_custom,
            &[Card::Replace, Card::Remove, Card::Insert, Card::Number],
        );
    });
}

fn section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    theme::card(ui, false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong(title);
        content(ui);
    });
}

/// The rules in effect, in the order they apply.
fn steps(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let language = app.language();
    let active: Vec<usize> = (0..app.rules.len())
        .filter(|&i| app.rules[i].enabled && !cards::is_untouched(&app.rules, i))
        .collect();
    let mut remove = None;
    let mut moved = None;
    section(ui, s.steps_title, |ui| {
        if active.is_empty() {
            ui.weak(s.steps_empty);
        }
        ui.spacing_mut().scroll.floating_allocated_width = 9.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height(STEPS_HEIGHT)
            // The panel grows with the steps instead of keeping its first height.
            .min_scrolled_height(STEPS_HEIGHT)
            // The step just added is the one to see.
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for (number, &index) in active.iter().enumerate() {
                    let text = rule_text(language, &app.rules[index]);
                    let line = ui.horizontal(|ui| {
                        rules::grip(ui, s, index, number + 1);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let button = ui.add(egui::Button::new("✖").small());
                            icons::name(&button, true, &format!("{}: {text}", s.remove_rule));
                            if button.on_hover_text(s.remove_rule).clicked() {
                                remove = Some(index);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(&text).truncate());
                            });
                        });
                    });
                    moved = moved.or(rules::drop_place(ui, line.response.rect, index));
                }
            });
    });
    if let Some((from, before)) = moved {
        app.move_rule(from, before);
    }
    if let Some(index) = remove {
        cards::remove(&mut app.rules, index);
        app.touch();
    }
}

/// What the study of the names found. Nothing is ticked beforehand.
fn suggestions(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let language = app.language();
    let mut change = None;
    let title = if app.study.running {
        format!("{}（{}）", s.analysis_title, s.analysis_running)
    } else {
        s.analysis_title.to_string()
    };
    section(ui, &title, |ui| {
        let analysis = &app.study.result;
        if analysis.names == 0 {
            ui.weak(s.analysis_none_listed);
        } else if analysis.suggestions.is_empty() {
            ui.weak(s.analysis_clean);
        }
        for (i, suggestion) in analysis.suggestions.iter().enumerate() {
            let label = finding_text(language, &suggestion.finding);
            let mut on = app.uses(&suggestion.rules);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.weak(format!("{} {}", suggestion.count, s.unit_items));
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let tick = egui::Checkbox::new(&mut on, &label);
                            let mut response = ui.add(tick);
                            if suggestion.finding.removes_text() {
                                response = response.on_hover_text(s.removes_text);
                            }
                            if response.changed() {
                                change = Some((suggestion.rules.clone(), on));
                            }
                        });
                    });
                });
                let example = |ui: &mut Ui, (old, new): &(String, String)| {
                    let job = theme::before_after(ui, old, new);
                    // Cut-off text shows in full when hovered.
                    ui.add(egui::Label::new(job).truncate());
                };
                ui.indent("examples", |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    if let Some(first) = suggestion.examples.first() {
                        example(ui, first);
                    }
                    if suggestion.examples.len() > 1 {
                        ui.collapsing(s.more_examples, |ui| {
                            for pair in &suggestion.examples[1..] {
                                example(ui, pair);
                            }
                        });
                    }
                });
            });
        }
        if !analysis.notes.is_empty() {
            ui.separator();
            for note in &analysis.notes {
                let text = note_text(language, note);
                ui.colored_label(ui.visuals().warn_fg_color, text);
            }
        }
    });
    if let Some((rules, on)) = change {
        app.set_use(&rules, on);
    }
}

/// Recipes one click away: the favourites, or else all that fit.
fn recipes(app: &mut App, ui: &mut Ui) {
    const SHOWN: usize = 8;
    let s = app.text();
    let mut chosen = None;
    section(ui, s.recipes, |ui| {
        let favourites = app.recipes.iter().any(|r| r.favourite);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let shown = app.recipes.iter().filter(|r| r.favourite || !favourites);
            for recipe in shown.take(SHOWN) {
                let button = ui.button(&recipe.preset.name);
                let help = if recipe.preset.description.is_empty() {
                    crate::ui::recipes::in_words(app, &recipe.preset.rules)
                } else {
                    recipe.preset.description.clone()
                };
                if button.on_hover_text(help).clicked() {
                    chosen = Some(recipe.id.clone());
                }
            }
            if ui.link(s.recipes_all).clicked() {
                app.dialog = Some(Dialog::Recipes);
            }
        });
    });
    if let Some(id) = chosen {
        app.use_recipe(&id);
    }
}

pub(super) struct Tool {
    pub label: &'static str,
    /// Shown on hover, where the label alone does not say enough.
    help: &'static str,
    action: RuleAction,
}

pub(super) struct Group {
    pub title: &'static str,
    /// Only one of the tools can be on.
    exclusive: bool,
    pub tools: Vec<Tool>,
}

fn cleanup(set: impl FnOnce(&mut RuleAction)) -> RuleAction {
    let mut action = RuleAction::Cleanup {
        trim: false,
        collapse_spaces: false,
        remove_copy_suffix: false,
        remove_shortcut_suffix: false,
        remove_urls: false,
        collapse_separators: false,
    };
    set(&mut action);
    action
}

pub(super) fn groups(s: &'static Strings) -> Vec<Group> {
    let tool = |label, help, action| Tool {
        label,
        help,
        action,
    };
    let brackets = |round, square, curly, corner| RuleAction::Brackets {
        round,
        square,
        curly,
        corner,
        keep_content: false,
    };
    let digits = |start, end| RuleAction::TrimDigits {
        start,
        end,
        separators: true,
    };
    let separators = |to: &str| RuleAction::Separators {
        space: true,
        underscore: true,
        hyphen: to == "-",
        dot: false,
        to: to.into(),
    };
    let case = |mode| RuleAction::Case { mode };
    let width = |to_full| RuleAction::Width {
        to_full,
        options: WidthOptions::default(),
    };
    let chinese = |to| RuleAction::Chinese { to };
    vec![
        Group {
            title: s.tools_remove,
            exclusive: false,
            tools: vec![
                tool(
                    s.tool_copy_marks,
                    s.tool_copy_marks_help,
                    cleanup(|a| {
                        if let RuleAction::Cleanup {
                            remove_copy_suffix, ..
                        } = a
                        {
                            *remove_copy_suffix = true;
                        }
                    }),
                ),
                tool(
                    s.tool_shortcut_marks,
                    s.tool_shortcut_marks_help,
                    cleanup(|a| {
                        if let RuleAction::Cleanup {
                            remove_shortcut_suffix,
                            ..
                        } = a
                        {
                            *remove_shortcut_suffix = true;
                        }
                    }),
                ),
                tool(
                    s.tool_urls,
                    s.tool_urls_help,
                    cleanup(|a| {
                        if let RuleAction::Cleanup { remove_urls, .. } = a {
                            *remove_urls = true;
                        }
                    }),
                ),
                tool(
                    s.tool_round,
                    s.tool_brackets_help,
                    brackets(true, false, false, false),
                ),
                tool(
                    s.tool_square,
                    s.tool_brackets_help,
                    brackets(false, true, false, false),
                ),
                tool(s.tool_leading_digits, "", digits(true, false)),
                tool(s.tool_trailing_digits, "", digits(false, true)),
            ],
        },
        Group {
            title: s.tools_tidy,
            exclusive: false,
            tools: vec![
                tool(
                    s.tool_spaces,
                    s.tool_spaces_help,
                    cleanup(|a| {
                        if let RuleAction::Cleanup {
                            trim,
                            collapse_spaces,
                            ..
                        } = a
                        {
                            (*trim, *collapse_spaces) = (true, true);
                        }
                    }),
                ),
                tool(
                    s.tool_repeated,
                    s.tool_repeated_help,
                    cleanup(|a| {
                        if let RuleAction::Cleanup {
                            collapse_separators,
                            ..
                        } = a
                        {
                            *collapse_separators = true;
                        }
                    }),
                ),
                tool(
                    s.tool_nfc,
                    s.tool_nfc_help,
                    RuleAction::Normalize {
                        form: NormalForm::Nfc,
                    },
                ),
                tool(
                    s.tool_extension,
                    s.tool_extension_help,
                    RuleAction::Extension {
                        mode: ExtensionMode::Unify,
                        value: String::new(),
                    },
                ),
            ],
        },
        Group {
            title: s.tools_separator,
            exclusive: true,
            tools: vec![
                tool(s.tool_underscore, s.tool_separator_help, separators("_")),
                tool(s.tool_hyphen, s.tool_separator_help, separators("-")),
                tool(s.tool_space, s.tool_separator_help, separators(" ")),
            ],
        },
        Group {
            title: s.tools_case,
            exclusive: true,
            tools: vec![
                tool(s.tool_lower, "", case(CaseMode::Lower)),
                tool(s.tool_upper, "", case(CaseMode::Upper)),
                tool(s.tool_title, "", case(CaseMode::Title)),
            ],
        },
        Group {
            title: s.tools_width,
            exclusive: true,
            tools: vec![
                tool(s.to_half, "", width(false)),
                tool(s.to_full, "", width(true)),
            ],
        },
        Group {
            title: s.tools_chinese,
            exclusive: true,
            tools: vec![
                tool(
                    s.tool_taiwan,
                    s.tool_taiwan_help,
                    chinese(ChineseVariant::Taiwan),
                ),
                tool(
                    s.tool_taiwan_words,
                    s.tool_taiwan_words_help,
                    chinese(ChineseVariant::TaiwanPhrases),
                ),
                tool(s.tool_simplified, "", chinese(ChineseVariant::Simplified)),
            ],
        },
    ]
}

fn tools(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let mut used = None;
    section(ui, s.tools_title, |ui| {
        for (g, group) in groups(s).iter().enumerate() {
            ui.add_space(1.0);
            ui.weak(group.title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (t, tool) in group.tools.iter().enumerate() {
                    let active = app.uses(&[Rule::new(tool.action.clone())]);
                    let mut response = theme::chip(ui, active, tool.label);
                    if !tool.help.is_empty() {
                        response = response.on_hover_text(tool.help);
                    }
                    if response.clicked() {
                        used = Some((g, t));
                    }
                }
            });
        }
    });
    if let Some((group, tool)) = used {
        use_tool(app, group, tool);
    }
}

/// Switches a tool on or off, and with it any other that excludes it.
pub(super) fn use_tool(app: &mut App, group: usize, tool: usize) {
    let groups = groups(app.text());
    let rule = |tool: &Tool| Rule::new(tool.action.clone());
    let chosen = [rule(&groups[group].tools[tool])];
    let on = !app.uses(&chosen);
    if on && groups[group].exclusive {
        let others: Vec<Rule> = groups[group].tools.iter().map(rule).collect();
        app.set_use(&others, false);
    }
    app.set_use(&chosen, on);
}

/// Text in the list's hint colour, for the empty list of the smart mode.
pub(super) fn welcome(ui: &mut Ui, s: &'static Strings) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.28).min(180.0));
        ui.label(RichText::new(s.welcome_title).heading());
        ui.add_space(6.0);
        for line in [s.welcome_1, s.welcome_2, s.welcome_3] {
            ui.label(line);
        }
        ui.add_space(6.0);
        ui.weak(s.empty_choose);
    });
}
