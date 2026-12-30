//! The rules on the right. The classic mode always shows five common ones; the
//! advanced mode offers every kind. They apply from top to bottom.

use egui::accesskit::Role;
use egui::{Align, Layout, Rect, RichText, Sense, Ui, WidgetInfo, vec2};
use rn_config::Language;
use rn_core::{
    Action as RuleAction, CaseMode, ChineseVariant, Existing, ExtensionMode, NormalForm,
    NumberOrder, Numbering, Occurrence, Position, Rule, Target, TemplateError, WidthOptions,
};

use crate::app::{Action, App};
use crate::cards::{self, Card, is_card};
use crate::i18n::Strings;
use crate::theme;
use crate::ui::icons;

pub(super) fn title(s: &'static Strings, action: &RuleAction) -> &'static str {
    match action {
        RuleAction::Replace { .. } => s.rule_replace,
        RuleAction::RemoveText { .. } => s.rule_remove_text,
        RuleAction::Wildcard { .. } => s.rule_wildcard,
        RuleAction::Regex { .. } => s.rule_regex,
        RuleAction::AddText { .. } => s.rule_add_text,
        RuleAction::Delete { .. } => s.rule_delete,
        RuleAction::Keep { .. } => s.rule_keep,
        RuleAction::Number { .. } => s.rule_number,
        RuleAction::Case { .. } => s.rule_case,
        RuleAction::Width { .. } => s.rule_width,
        RuleAction::Extension { .. } => s.rule_extension,
        RuleAction::Template { .. } => s.rule_template,
        RuleAction::Cleanup { .. } => s.rule_cleanup,
        RuleAction::RemoveAffix { .. } => s.rule_affix,
        RuleAction::Cut { .. } => s.rule_cut,
        RuleAction::Brackets { .. } => s.rule_brackets,
        RuleAction::TrimDigits { .. } => s.rule_digits,
        RuleAction::Separators { .. } => s.rule_separators,
        RuleAction::PadNumbers { .. } => s.rule_pad,
        RuleAction::Normalize { .. } => s.rule_normalize,
        RuleAction::Chinese { .. } => s.rule_chinese,
    }
}

fn card_title(s: &'static Strings, card: Card) -> &'static str {
    match card {
        Card::Replace => s.card_replace,
        Card::Remove => s.card_remove,
        Card::Insert => s.card_insert,
        Card::Number => s.card_number,
        Card::Extension => s.card_extension,
    }
}

/// Every kind of rule, as it is when added, by what it is for.
pub(super) fn new_actions(s: &'static Strings) -> [(&'static str, Vec<RuleAction>); 5] {
    let text = String::new;
    [
        (
            s.group_text,
            vec![
                Card::Replace.default_action(),
                Card::Remove.default_action(),
                RuleAction::Wildcard {
                    pattern: text(),
                    replacement: text(),
                    case_sensitive: false,
                },
                RuleAction::Regex {
                    pattern: text(),
                    replacement: text(),
                    case_sensitive: false,
                    first_only: false,
                },
                Card::Insert.default_action(),
                RuleAction::RemoveAffix {
                    prefix: text(),
                    suffix: text(),
                    case_sensitive: false,
                },
                RuleAction::Cut {
                    marker: text(),
                    after: false,
                    include_marker: false,
                    case_sensitive: false,
                },
            ],
        ),
        (
            s.group_position,
            vec![
                RuleAction::Delete {
                    skip: 0,
                    count: 0,
                    from_end: false,
                },
                RuleAction::Keep {
                    skip: 0,
                    count: 10,
                    from_end: false,
                },
            ],
        ),
        (
            s.group_tidy,
            vec![
                RuleAction::Cleanup {
                    trim: true,
                    collapse_spaces: true,
                    remove_copy_suffix: false,
                    remove_shortcut_suffix: false,
                    remove_urls: false,
                    collapse_separators: false,
                },
                RuleAction::Brackets {
                    round: true,
                    square: true,
                    curly: false,
                    corner: false,
                    keep_content: false,
                },
                RuleAction::TrimDigits {
                    start: true,
                    end: false,
                    separators: true,
                },
                RuleAction::Separators {
                    space: true,
                    underscore: true,
                    hyphen: false,
                    dot: false,
                    to: "_".into(),
                },
            ],
        ),
        (
            s.group_convert,
            vec![
                RuleAction::Case {
                    mode: CaseMode::Lower,
                },
                RuleAction::Width {
                    to_full: false,
                    options: WidthOptions::default(),
                },
                RuleAction::Normalize {
                    form: NormalForm::Nfc,
                },
                RuleAction::Chinese {
                    to: ChineseVariant::Taiwan,
                },
                Card::Extension.default_action(),
            ],
        ),
        (
            s.group_build,
            vec![
                Card::Number.default_action(),
                RuleAction::PadNumbers {
                    width: 2,
                    occurrence: Occurrence::Last,
                },
                RuleAction::template(text()),
            ],
        ),
    ]
}

enum Change {
    Up(usize),
    Down(usize),
    Remove(usize),
    Copy(usize),
}

/// The rule being dragged to another place.
#[derive(Clone, Copy)]
struct DraggedRule(usize);

/// The number of a rule in the list, and the grip to drag it by.
pub(super) fn grip(ui: &mut Ui, s: &'static Strings, rule: usize, number: usize) {
    let size = vec2(26.0, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::drag());
    let strong = response.hovered() || response.dragged();
    let dots = rect.left_center() + vec2(5.0, 0.0);
    icons::grip(ui, dots, strong);
    ui.painter().text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        number,
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().weak_text_color(),
    );
    icons::name(&response, true, &format!("{}: {number}", s.drag_rule));
    response.dnd_set_drag_payload(DraggedRule(rule));
    response
        .on_hover_text(s.drag_rule)
        .on_hover_cursor(egui::CursorIcon::Grab);
}

/// Shows where a dragged rule would go, above or below the one drawn in `rect`.
/// Once it is let go, returns which rule goes before which.
pub(super) fn drop_place(ui: &Ui, rect: Rect, rule: usize) -> Option<(usize, usize)> {
    if !egui::DragAndDrop::has_payload_of_type::<DraggedRule>(ui.ctx()) {
        return None;
    }
    // Up to the middle of the gap to the next one.
    let area = rect.expand2(vec2(0.0, ui.spacing().item_spacing.y * 0.5));
    let area = ui.interact(area, ui.scope_id().with(("drop", rule)), Sense::hover());
    let held = area.dnd_hover_payload::<DraggedRule>()?;
    let below = ui.ctx().pointer_latest_pos()?.y > rect.center().y;
    let y = if below { rect.bottom() } else { rect.top() };
    let line = egui::Stroke::new(2.0, theme::ACCENT);
    ui.painter().hline(rect.x_range(), y, line);
    area.dnd_release_payload::<DraggedRule>()?;
    Some((held.0, rule + usize::from(below)))
}

/// Lays out labelled fields so that they line up.
#[derive(Clone, Copy)]
struct Form {
    s: &'static Strings,
    label: f32,
}

impl Form {
    fn new(app: &App) -> Form {
        Form {
            s: app.text(),
            label: match app.language() {
                Language::ZhTw => 62.0,
                Language::En => 84.0,
            },
        }
    }
}

fn header(app: &mut App, ui: &mut Ui, title: &str, more: bool) {
    let s = app.text();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.heading(title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(s.reset_rules).clicked() {
                app.reset_rules();
            }
            if !more {
                return;
            }
            let mut chosen = None;
            ui.menu_button(s.other_rules, |ui| {
                for (_, actions) in new_actions(s) {
                    for action in actions {
                        if ui.button(self::title(s, &action)).clicked() {
                            chosen = Some(action);
                            ui.close();
                        }
                    }
                }
            });
            if let Some(action) = chosen {
                app.rules.push(Rule::new(action));
                app.touch();
            }
        });
    });
    if app.csv.is_some() {
        ui.colored_label(ui.visuals().warn_fg_color, s.csv_active);
    }
}

/// The classic mode: the five cards and whatever was added to them.
pub(super) fn classic(app: &mut App, ui: &mut Ui) {
    header(app, ui, app.text().rules, true);
    ui.separator();
    theme::panel_scroll(ui, |ui| list(app, ui, &|_, _| true, false));
}

/// The advanced mode: every kind of rule and the CSV tables.
pub(super) fn advanced(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let s = app.text();
    header(app, ui, s.advanced_title, false);
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for (name, kinds) in new_actions(s) {
            ui.menu_button(format!("{name} ⏷"), |ui| {
                for action in kinds {
                    if ui.button(title(s, &action)).clicked() {
                        chosen = Some(action);
                        ui.close();
                    }
                }
            });
        }
    });
    if let Some(action) = chosen {
        app.rules.push(Rule::new(action));
        app.touch();
    }
    ui.horizontal_wrapped(|ui| {
        ui.weak("CSV");
        if ui.button(s.import_csv).clicked() {
            actions.push(Action::ImportCsv);
        }
        let listed = !app.rows.is_empty();
        if ui
            .add_enabled(listed, egui::Button::new(s.export_csv))
            .clicked()
        {
            actions.push(Action::ExportCsv);
        }
        if app.csv.is_some() && ui.button(s.close_csv).clicked() {
            app.close_csv();
        }
    });
    ui.separator();
    let used = |rules: &[Rule], i: usize| !cards::is_untouched(rules, i);
    if !(0..app.rules.len()).any(|i| used(&app.rules, i)) {
        ui.weak(s.advanced_empty);
    }
    theme::panel_scroll(ui, |ui| list(app, ui, &used, true));
}

/// Some of the cards, folded away under a title.
pub(super) fn cards(app: &mut App, ui: &mut Ui, title: &str, shown: &[Card]) {
    egui::CollapsingHeader::new(RichText::new(title).strong())
        .id_salt("cards")
        .show_unindented(ui, |ui| {
            let wanted = |rules: &[Rule], i: usize| {
                is_card(rules, i) && Card::of(&rules[i].action).is_some_and(|c| shown.contains(&c))
            };
            list(app, ui, &wanted, false);
        });
}

/// Switches a rule on or off by its name. The name keeps clear of the
/// `buttons` that follow on the same line.
fn switch(ui: &mut Ui, enabled: &mut bool, name: &str, buttons: usize) {
    // What is in brackets explains the rule in the menu it is added from.
    let short = name.split(['（', '(']).next().unwrap_or(name).trim_end();
    let room = ui.available_width() - buttons as f32 * 27.0;
    let size = vec2(room.max(60.0), ui.spacing().interact_size.y);
    let layout = Layout::left_to_right(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        ui.checkbox(enabled, RichText::new(short).strong())
            .on_hover_text(name);
    });
}

/// The rules that `wanted` picks. With `free`, cards may be removed like any
/// other rule.
fn list(app: &mut App, ui: &mut Ui, wanted: &dyn Fn(&[Rule], usize) -> bool, free: bool) {
    let form = Form::new(app);
    let s = form.s;
    let before = app.rules.clone();
    let error = app
        .rule_error
        .as_ref()
        .map(|e| (e.rule(), describe_error(s, e)));
    let mut change = None;
    let mut moved = None;
    let mut blocks = None;
    let shown: Vec<usize> = (0..app.rules.len())
        .filter(|&i| wanted(&app.rules, i))
        .collect();
    let count = shown.len();
    ui.spacing_mut().item_spacing.y = 4.0;
    for (at, i) in shown.into_iter().enumerate() {
        let card = is_card(&app.rules, i)
            .then(|| Card::of(&app.rules[i].action))
            .flatten();
        // The names of the cards are short enough for all to go on one line.
        let removable = free || card.is_none();
        let rule = &mut app.rules[i];
        let targeted = !matches!(rule.action, RuleAction::Extension { .. });
        let message = error
            .as_ref()
            .filter(|(at, _)| *at == i)
            .map(|(_, message)| message.as_str());
        ui.push_id(i, |ui| {
            let frame = theme::card(ui, rule.enabled).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    grip(ui, s, i, at + 1);
                    let name = card.map_or_else(|| title(s, &rule.action), |c| card_title(s, c));
                    if removable {
                        let buttons = 3 + usize::from(free);
                        switch(ui, &mut rule.enabled, name, buttons);
                    } else {
                        ui.checkbox(&mut rule.enabled, RichText::new(name).strong());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let mut small = |enabled, glyph: &str, action: &str| {
                            let button = egui::Button::new(glyph).small();
                            let button = ui.add_enabled(enabled, button);
                            icons::name(&button, enabled, &format!("{action}: {name}"));
                            button.on_hover_text(action).clicked()
                        };
                        if removable && small(true, "✖", s.remove_rule) {
                            change = Some(Change::Remove(i));
                        }
                        if free && small(true, "⧉", s.copy_rule) {
                            change = Some(Change::Copy(i));
                        }
                        if small(at + 1 < count, "⏷", s.move_down) {
                            change = Some(Change::Down(i));
                        }
                        if small(at > 0, "⏶", s.move_up) {
                            change = Some(Change::Up(i));
                        }
                        if targeted && !removable {
                            ui.add_space(4.0);
                            target_choice(s, ui, &mut rule.target);
                        }
                    });
                });
                if targeted && removable {
                    form.row(ui, s.apply_to, |ui| target_choice(s, ui, &mut rule.target));
                }
                // Filling something in switches the rule on.
                let was = rule.action.clone();
                if parameters(form, ui, &mut rule.action) {
                    blocks = Some(i);
                }
                if rule.action != was {
                    rule.enabled = true;
                }
                if let Some(message) = message {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
            });
            moved = moved.or(drop_place(ui, frame.response.rect, i));
        });
    }

    let rules = &mut app.rules;
    let next = |i: usize, step: isize| {
        // Skip rules this view does not show, so that a move is always seen.
        let mut at = i.checked_add_signed(step);
        while let Some(j) = at.filter(|j| *j < before.len()) {
            if wanted(&before, j) {
                return Some(j);
            }
            at = j.checked_add_signed(step);
        }
        None
    };
    match change {
        Some(Change::Up(i)) => {
            let rule = rules.remove(i);
            rules.insert(next(i, -1).unwrap_or(0), rule);
        }
        Some(Change::Down(i)) => {
            let rule = rules.remove(i);
            let at = next(i, 1).unwrap_or(rules.len());
            rules.insert(at, rule);
        }
        Some(Change::Remove(i)) => cards::remove(rules, i),
        Some(Change::Copy(i)) => {
            let copy = rules[i].clone();
            rules.insert(i + 1, copy);
        }
        None => {}
    }
    if app.rules != before {
        app.touch();
    } else if let Some((from, before)) = moved {
        app.move_rule(from, before);
    } else if let Some(at) = blocks {
        app.show_blocks(at);
    }
}

pub(super) fn describe_error(s: &'static Strings, error: &rn_core::CompileError) -> String {
    let detail = match error {
        rn_core::CompileError::Pattern { message, .. } => message.clone(),
        // Nothing is wrong yet if something is only left to fill in.
        rn_core::CompileError::Template {
            error: error @ TemplateError::Unfilled(_),
            ..
        } => return template_error(s, error),
        rn_core::CompileError::Template { error, .. } => template_error(s, error),
    };
    format!("{}: {detail}", s.rule_error)
}

pub(super) fn template_error(s: &'static Strings, error: &TemplateError) -> String {
    match error {
        TemplateError::Unclosed => "{ … }".to_string(),
        TemplateError::UnknownToken(t) | TemplateError::BadArgument(t) => format!("{{{t}}}"),
        TemplateError::Unfilled(label) => format!("{} {label}", s.fill_in),
    }
}

pub(super) fn number_orders(s: &'static Strings) -> [(NumberOrder, &'static str); 5] {
    [
        (NumberOrder::List, s.order_list),
        (NumberOrder::Name, s.order_name),
        (NumberOrder::Taken, s.order_taken),
        (NumberOrder::Modified, s.order_modified),
        (NumberOrder::Created, s.order_created),
    ]
}

pub(super) fn existing_numbers(s: &'static Strings) -> [(Existing, &'static str); 3] {
    [
        (Existing::Ignore, s.existing_ignore),
        (Existing::Continue, s.existing_continue),
        (Existing::FillGaps, s.existing_fill),
    ]
}

fn target_choice(s: &'static Strings, ui: &mut Ui, target: &mut Target) -> egui::Response {
    let name = |t| match t {
        Target::Stem => s.target_stem,
        Target::Extension => s.target_extension,
        Target::Full => s.target_full,
    };
    let response = egui::ComboBox::from_id_salt("target")
        .selected_text(name(*target))
        .width(70.0)
        .show_ui(ui, |ui| {
            for t in [Target::Stem, Target::Extension, Target::Full] {
                ui.selectable_value(target, t, name(t));
            }
        })
        .response;
    let current = name(*target);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, s.apply_to);
        info.current_text_value = Some(current.to_string());
        info
    });
    response.on_hover_text(s.apply_to)
}

impl Form {
    /// A label of fixed width followed by a control that it names.
    fn row(self, ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui) -> egui::Response) {
        ui.horizontal(|ui| {
            let size = vec2(self.label, ui.spacing().interact_size.y);
            let layout = Layout::left_to_right(Align::Center);
            let label = ui
                .allocate_ui_with_layout(size, layout, |ui| {
                    ui.set_min_width(size.x);
                    ui.label(text)
                })
                .inner;
            add(ui).labelled_by(label.id);
        });
    }

    fn field(self, ui: &mut Ui, text: &str, value: &mut String) {
        self.row(ui, text, |ui| {
            ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY))
        });
    }

    fn number<N: egui::emath::Numeric>(
        self,
        ui: &mut Ui,
        text: &str,
        value: &mut N,
        range: std::ops::RangeInclusive<N>,
    ) {
        self.row(ui, text, |ui| {
            ui.add(egui::DragValue::new(value).range(range).speed(0.1))
        });
    }

    /// Two numbers on one line.
    fn numbers<A: egui::emath::Numeric, B: egui::emath::Numeric>(
        self,
        ui: &mut Ui,
        first: (&str, &mut A, std::ops::RangeInclusive<A>),
        second: (&str, &mut B, std::ops::RangeInclusive<B>),
    ) {
        self.row_pair(
            ui,
            first.0,
            |ui| ui.add(egui::DragValue::new(first.1).range(first.2).speed(0.1)),
            second.0,
            |ui| ui.add(egui::DragValue::new(second.1).range(second.2).speed(0.1)),
        );
    }

    fn row_pair(
        self,
        ui: &mut Ui,
        first: &str,
        add_first: impl FnOnce(&mut Ui) -> egui::Response,
        second: &str,
        add_second: impl FnOnce(&mut Ui) -> egui::Response,
    ) {
        ui.horizontal(|ui| {
            let size = vec2(self.label, ui.spacing().interact_size.y);
            let layout = Layout::left_to_right(Align::Center);
            let label = ui
                .allocate_ui_with_layout(size, layout, |ui| {
                    ui.set_min_width(size.x);
                    ui.label(first)
                })
                .inner;
            add_first(ui).labelled_by(label.id);
            ui.add_space(10.0);
            let label = ui.label(second);
            add_second(ui).labelled_by(label.id);
        });
    }

    fn choice<T: PartialEq + Copy>(
        self,
        ui: &mut Ui,
        text: &str,
        value: &mut T,
        options: &[(T, &str)],
    ) {
        self.row(ui, text, |ui| {
            let current = options
                .iter()
                .find(|(v, _)| v == value)
                .map_or("", |(_, name)| name);
            egui::ComboBox::from_id_salt(text)
                .selected_text(current)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for (option, name) in options {
                        ui.selectable_value(value, *option, *name);
                    }
                })
                .response
        });
    }

    fn position(self, ui: &mut Ui, position: &mut Position) {
        let s = self.s;
        let (mut kind, mut index) = match *position {
            Position::Start => (0u8, 1usize),
            Position::End => (1, 1),
            Position::FromStart(n) => (2, n),
            Position::FromEnd(n) => (3, n),
        };
        self.choice(
            ui,
            s.position,
            &mut kind,
            &[
                (0, s.at_start),
                (1, s.at_end),
                (2, s.from_start),
                (3, s.from_end),
            ],
        );
        if kind >= 2 {
            self.number(ui, "N", &mut index, 0..=4096);
        }
        *position = match kind {
            0 => Position::Start,
            1 => Position::End,
            2 => Position::FromStart(index),
            _ => Position::FromEnd(index),
        };
    }

    /// Removing is by text or by position: two kinds of rule behind one card.
    fn remove_mode(self, ui: &mut Ui, action: &mut RuleAction) {
        let by_position = matches!(action, RuleAction::Delete { .. });
        ui.horizontal(|ui| {
            if ui.radio(!by_position, self.s.remove_by_text).clicked() && by_position {
                *action = Card::Remove.default_action();
            }
            if ui.radio(by_position, self.s.remove_by_position).clicked() && !by_position {
                *action = RuleAction::Delete {
                    skip: 0,
                    count: 0,
                    from_end: false,
                };
            }
        });
    }

    /// In which order to number, and what to do about numbers in use.
    fn numbering(self, ui: &mut Ui, numbering: &mut Numbering) {
        let s = self.s;
        ui.collapsing(s.number_more, |ui| {
            self.choice(ui, s.number_order, &mut numbering.order, &number_orders(s));
            self.choice(
                ui,
                s.number_existing,
                &mut numbering.existing,
                &existing_numbers(s),
            );
            ui.checkbox(&mut numbering.descending, s.number_descending);
            ui.weak(s.number_order_help);
        });
    }

    fn token_help(self, ui: &mut Ui) {
        ui.collapsing(self.s.token_help_title, |ui| ui.label(self.s.token_help));
    }
}

/// Returns whether the user wants to see the rule in the block editor.
fn parameters(form: Form, ui: &mut Ui, action: &mut RuleAction) -> bool {
    let s = form.s;
    let mut blocks = false;
    if matches!(
        action,
        RuleAction::RemoveText { .. } | RuleAction::Delete { .. }
    ) {
        form.remove_mode(ui, action);
    }
    match action {
        RuleAction::Replace {
            find,
            replace,
            case_sensitive,
            occurrence,
        } => {
            form.field(ui, s.find, find);
            form.field(ui, s.replace_with, replace);
            ui.horizontal(|ui| {
                ui.checkbox(case_sensitive, s.case_sensitive);
                ui.add_space(8.0);
                let label = ui.label(s.occurrence);
                let options = [
                    (Occurrence::All, s.occurrence_all),
                    (Occurrence::First, s.occurrence_first),
                    (Occurrence::Last, s.occurrence_last),
                ];
                let current = options
                    .iter()
                    .find(|(v, _)| v == occurrence)
                    .map_or("", |(_, name)| name);
                egui::ComboBox::from_id_salt("occurrence")
                    .selected_text(current)
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        for (option, name) in options {
                            ui.selectable_value(occurrence, option, name);
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
        }
        RuleAction::RemoveText {
            text,
            case_sensitive,
        } => {
            form.field(ui, s.remove_text, text);
            ui.checkbox(case_sensitive, s.case_sensitive);
        }
        RuleAction::Wildcard {
            pattern,
            replacement,
            case_sensitive,
        } => {
            form.field(ui, s.pattern, pattern);
            form.field(ui, s.replace_with, replacement);
            ui.checkbox(case_sensitive, s.case_sensitive);
            ui.weak(s.wildcard_help);
        }
        RuleAction::Regex {
            pattern,
            replacement,
            case_sensitive,
            first_only,
        } => {
            form.field(ui, s.pattern, pattern);
            form.field(ui, s.replace_with, replacement);
            ui.checkbox(case_sensitive, s.case_sensitive);
            ui.checkbox(first_only, s.first_only);
            ui.weak(s.regex_help);
        }
        RuleAction::AddText { text, position } => {
            form.field(ui, s.insert_text, text);
            form.position(ui, position);
            form.token_help(ui);
        }
        RuleAction::Delete {
            skip,
            count,
            from_end,
        }
        | RuleAction::Keep {
            skip,
            count,
            from_end,
        } => {
            form.numbers(ui, (s.skip, skip, 0..=4096), (s.count, count, 0..=4096));
            ui.checkbox(from_end, s.count_from_end);
        }
        RuleAction::Number {
            start,
            step,
            padding,
            separator,
            position,
            per_folder,
            numbering,
        } => {
            form.numbers(
                ui,
                (s.start_at, start, -1_000_000_000..=1_000_000_000),
                (s.step, step, -1_000_000..=1_000_000),
            );
            form.row_pair(
                ui,
                s.padding,
                |ui| ui.add(egui::DragValue::new(padding).range(0..=12).speed(0.1)),
                s.separator,
                |ui| ui.add(egui::TextEdit::singleline(separator).desired_width(48.0)),
            );
            form.position(ui, position);
            ui.checkbox(per_folder, s.per_folder);
            form.numbering(ui, numbering);
        }
        RuleAction::Case { mode } => form.choice(
            ui,
            s.rule_case,
            mode,
            &[
                (CaseMode::Upper, s.case_upper),
                (CaseMode::Lower, s.case_lower),
                (CaseMode::Title, s.case_title),
                (CaseMode::Sentence, s.case_sentence),
                (CaseMode::Swap, s.case_swap),
            ],
        ),
        RuleAction::Width { to_full, options } => {
            ui.radio_value(to_full, false, s.to_half);
            ui.radio_value(to_full, true, s.to_full);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut options.alphanumeric, s.width_alnum);
                ui.checkbox(&mut options.symbols, s.width_symbols);
                ui.checkbox(&mut options.space, s.width_space);
                ui.checkbox(&mut options.katakana, s.width_kana);
            });
        }
        RuleAction::Extension { mode, value } => {
            form.choice(
                ui,
                s.ext_mode,
                mode,
                &[
                    (ExtensionMode::Lower, s.ext_lower),
                    (ExtensionMode::Upper, s.ext_upper),
                    (ExtensionMode::Unify, s.ext_unify),
                    (ExtensionMode::Replace, s.ext_replace),
                    (ExtensionMode::Append, s.ext_append),
                    (ExtensionMode::Remove, s.ext_remove),
                ],
            );
            if matches!(mode, ExtensionMode::Replace | ExtensionMode::Append) {
                form.field(ui, s.ext_value, value);
            }
        }
        RuleAction::Template {
            template,
            numbering,
        } => {
            form.field(ui, s.template, template);
            blocks = ui.button(s.blocks_open).clicked();
            form.numbering(ui, numbering);
            form.token_help(ui);
        }
        RuleAction::Cleanup {
            trim,
            collapse_spaces,
            remove_copy_suffix,
            remove_shortcut_suffix,
            remove_urls,
            collapse_separators,
        } => {
            ui.checkbox(trim, s.cleanup_trim);
            ui.checkbox(collapse_spaces, s.cleanup_spaces);
            ui.checkbox(collapse_separators, s.cleanup_repeated);
            ui.checkbox(remove_copy_suffix, s.cleanup_copy);
            ui.checkbox(remove_shortcut_suffix, s.cleanup_shortcut);
            ui.checkbox(remove_urls, s.cleanup_urls);
        }
        RuleAction::RemoveAffix {
            prefix,
            suffix,
            case_sensitive,
        } => {
            form.field(ui, s.affix_start, prefix);
            form.field(ui, s.affix_end, suffix);
            ui.checkbox(case_sensitive, s.case_sensitive);
        }
        RuleAction::Cut {
            marker,
            after,
            include_marker,
            case_sensitive,
        } => {
            form.field(ui, s.cut_marker, marker);
            ui.horizontal(|ui| {
                ui.radio_value(after, false, s.cut_before);
                ui.radio_value(after, true, s.cut_after);
            });
            ui.horizontal(|ui| {
                ui.checkbox(include_marker, s.cut_include);
                ui.checkbox(case_sensitive, s.case_sensitive);
            });
        }
        RuleAction::Brackets {
            round,
            square,
            curly,
            corner,
            keep_content,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(round, "( )");
                ui.checkbox(square, "[ ]【 】");
                ui.checkbox(curly, "{ }");
                ui.checkbox(corner, "「 」《 》");
            });
            ui.checkbox(keep_content, s.brackets_keep);
        }
        RuleAction::TrimDigits {
            start,
            end,
            separators,
        } => {
            ui.horizontal(|ui| {
                ui.checkbox(start, s.digits_start);
                ui.checkbox(end, s.digits_end);
            });
            ui.checkbox(separators, s.digits_separators);
        }
        RuleAction::Separators {
            space,
            underscore,
            hyphen,
            dot,
            to,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(space, s.tool_space);
                ui.checkbox(underscore, "_");
                ui.checkbox(hyphen, "-");
                ui.checkbox(dot, ".");
            });
            form.field(ui, s.separators_to, to);
        }
        RuleAction::PadNumbers { width, occurrence } => {
            form.number(ui, s.padding, width, 1..=12);
            form.choice(
                ui,
                s.occurrence,
                occurrence,
                &[
                    (Occurrence::Last, s.occurrence_last),
                    (Occurrence::First, s.occurrence_first),
                    (Occurrence::All, s.occurrence_all),
                ],
            );
        }
        RuleAction::Normalize { form: normal } => {
            ui.radio_value(normal, NormalForm::Nfc, s.normal_nfc);
            ui.radio_value(normal, NormalForm::Nfkc, s.normal_nfkc);
        }
        RuleAction::Chinese { to } => {
            ui.radio_value(to, ChineseVariant::Taiwan, s.tool_taiwan)
                .on_hover_text(s.tool_taiwan_help);
            ui.radio_value(to, ChineseVariant::TaiwanPhrases, s.tool_taiwan_words)
                .on_hover_text(s.tool_taiwan_words_help);
            ui.radio_value(to, ChineseVariant::Simplified, s.tool_simplified);
        }
    }
    blocks
}
