//! The list: a tick, the current name and the new one, side by side. Dragging
//! over part of a name selects it, for rules made with the right button.

use std::ops::Range;
use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Button, Color32, Galley, Key, Layout, PointerButton, Pos2, Rect, Response, RichText,
    Sense, TextEdit, Ui, WidgetInfo, vec2,
};
use egui_extras::{Column, TableBuilder, TableRow};
use rn_config::Mode;
use rn_core::{Edit, Generalize, changed_spans, snap_to_characters, split_name};
use rn_safety::{PlanEntry, Severity};

use crate::app::{App, Dialog, Editing, Filter, Picked, SortKey};
use crate::i18n::{Strings, issue_text, tick_label};
use crate::theme;
use crate::ui::format::{file_time, size_text};
use crate::ui::icons::{self, Icon};

const HANDLE: f32 = 12.0;
const CHECK: f32 = 26.0;
const STATUS: f32 = 90.0;
const FOLDER: f32 = 110.0;
const SIZE: f32 = 70.0;
const MODIFIED: f32 = 116.0;
/// The narrowest a name column may be.
const NAME: f32 = 110.0;
const ROW: f32 = 20.0;

pub(super) fn entry(app: &App, row: usize) -> Option<&PlanEntry> {
    let preview = app.preview.as_ref()?;
    let index = (*preview.entry_of_row.get(row)?)?;
    preview.plan.entries.get(index)
}

/// Rows that pass the name filter and the "show" choice, in list order.
pub(super) fn visible_rows(app: &App) -> Vec<usize> {
    (0..app.rows.len())
        .filter(|&i| app.rows[i].matches)
        .filter(|&i| match app.filter {
            Filter::All => true,
            Filter::Changed => entry(app, i).is_some_and(PlanEntry::changed),
            Filter::Errors => entry(app, i).and_then(PlanEntry::severity) == Some(Severity::Error),
            Filter::Warnings => {
                entry(app, i).and_then(PlanEntry::severity) == Some(Severity::Warning)
            }
        })
        .collect()
}

/// What to say in place of an empty list.
fn placeholder(app: &mut App, ui: &mut Ui) -> bool {
    let s = app.text();
    if let Some(loading) = &app.loading {
        let found = loading.found;
        let mut stop = false;
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.spinner();
            ui.label(if found > 0 {
                format!("{}　{} {found}", s.reading, s.found)
            } else {
                s.reading.to_string()
            });
            stop = ui.button(s.stop).clicked();
        });
        if stop {
            app.stop_loading();
        }
        return true;
    }
    let message = if let Some(error) = &app.list_error {
        error.clone()
    } else if !app.rows.is_empty() {
        return false;
    } else if app.folder.is_some() {
        s.empty_folder.to_string()
    } else if app.busy.is_some() {
        String::new()
    } else if app.mode() == Mode::Smart {
        super::smart::welcome(ui, s);
        return true;
    } else {
        s.empty_choose.to_string()
    };
    ui.centered_and_justified(|ui| ui.weak(message));
    true
}

/// What marks the rows of one plan entry as wrong.
#[derive(Clone, Copy)]
struct Marking {
    error: Option<bool>,
    across: egui::Rangef,
}

/// Adds a cell, painting behind it, gaps to its neighbours included, when the
/// row has a problem.
fn cell(row: &mut TableRow<'_, '_>, marking: Marking, add: impl FnOnce(&mut Ui)) {
    row.col(|ui| {
        if let Some(error) = marking.error {
            let gap = ui.spacing().item_spacing * 0.5;
            let behind = ui.max_rect().expand2(gap);
            let clip =
                Rect::from_x_y_ranges(marking.across, ui.clip_rect().y_range().expand(gap.y));
            egui::Painter::new(ui.ctx().clone(), ui.layer_id(), clip).rect_filled(
                behind,
                0.0,
                theme::problem_fill(ui.visuals(), error),
            );
        }
        add(ui);
    });
}

/// Width the table needs besides its two name columns: the other columns, the
/// margins and lines of every column and any room kept for the scroll bar.
fn other_width(folder: bool, ui: &Ui) -> f32 {
    let columns = HANDLE + CHECK + STATUS + SIZE + MODIFIED + if folder { FOLDER } else { 0.0 };
    let count = if folder { 8.0 } else { 7.0 };
    let visuals = ui.visuals();
    columns
        + count * visuals.table.cell_margin.sum().x
        + (count - 1.0) * visuals.table_resize_stroke().width
        + ui.spacing().scroll.allocated_width()
        // Rounding must not be what brings up a sideways scroll bar.
        + 2.0
}

/// The folder column: where below the listed folder, or the whole path in a
/// list the user put together.
fn location(listed: Option<&Path>, parent: &Path) -> String {
    match listed.and_then(|folder| parent.strip_prefix(folder).ok()) {
        Some(below) => below.to_string_lossy().into_owned(),
        None => parent.to_string_lossy().into_owned(),
    }
}

/// The title of a column to sort by.
fn title(ui: &mut Ui, label: &str, key: SortKey, sort: Option<(SortKey, bool)>) -> bool {
    let arrow = match sort {
        Some((current, reverse)) if current == key => {
            if reverse {
                "  ⏷"
            } else {
                "  ⏶"
            }
        }
        _ => "",
    };
    let text = RichText::new(format!("{label}{arrow}")).strong();
    ui.add(egui::Button::new(text).frame(false)).clicked()
}

/// The byte of `text` under the pointer.
fn byte_at(galley: &Galley, text: &str, origin: Pos2, pointer: Pos2) -> usize {
    // Everything beyond an ellipsis counts as the end of the name.
    if galley.elided && pointer.x >= origin.x + galley.size().x - 8.0 {
        return text.len();
    }
    // A row is one line high, so only the sideways position matters.
    let within = vec2(pointer.x - origin.x, galley.size().y * 0.5);
    let index = galley.cursor_from_pos(within).index.0;
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// What the pointer did to a name.
#[derive(Default)]
struct NameEvents {
    clicked: bool,
    double_clicked: bool,
    picked: Option<Picked>,
    edit: Option<PickAction>,
}

/// Where to move a row without dragging it.
#[derive(Clone, Copy)]
enum Move {
    Up,
    Down,
    Top,
    Bottom,
}

/// The row being dragged to another place in the list.
#[derive(Clone, Copy)]
struct DraggedRow(usize);

enum PickAction {
    /// Type the new name.
    Edit,
    /// Go back to the name the rules give.
    Release,
    Guess,
    Move(Move),
    Apply(Edit),
    Replace,
    Tick,
    How(Generalize),
    All(bool),
}

struct NameCell<'a> {
    text: &'a str,
    colour: Color32,
    spans: &'a [Range<usize>],
    mark: theme::Mark,
    /// The list row, and whether this is its new name.
    row: usize,
    in_new: bool,
    ticked: bool,
}

/// A name whose text can be selected by dragging.
fn name_cell(app: &App, ui: &mut Ui, cell: &NameCell<'_>) -> NameEvents {
    let mut events = NameEvents::default();
    let size = vec2(ui.available_width(), ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, cell.text));

    let mut job = theme::marked(ui, cell.text, cell.colour, cell.spans, cell.mark);
    job.wrap.max_width = rect.width();
    let galley = ui.painter().layout_job(job);
    let origin = Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5);

    if response.dragged_by(PointerButton::Primary) {
        let ends = ui.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
        if let (Some(from), Some(to)) = ends {
            let a = byte_at(&galley, cell.text, origin, from);
            let b = byte_at(&galley, cell.text, origin, to);
            let range = snap_to_characters(cell.text, a.min(b)..a.max(b));
            events.picked = Some(Picked {
                row: cell.row,
                in_new: cell.in_new,
                name: cell.text.to_string(),
                range,
            });
        }
    }
    let picked = app
        .picked
        .as_ref()
        .filter(|p| p.row == cell.row && p.in_new == cell.in_new && p.name == cell.text);
    if let Some(picked) = picked {
        let x = |byte: usize| {
            let characters = cell.text[..byte].chars().count();
            let cursor = egui::text::CCursor::new(characters);
            origin.x + galley.pos_from_cursor(cursor).left()
        };
        let (left, right) = (x(picked.range.start), x(picked.range.end));
        let area = Rect::from_x_y_ranges(left..=right.min(rect.right()), rect.y_range());
        ui.painter()
            .rect_filled(area, 2.0, ui.visuals().selection.bg_fill);
    }
    let elided = galley.elided;
    ui.painter().galley(origin, galley, cell.colour);

    // The pointer shows that text can be selected here.
    let response = response.on_hover_cursor(egui::CursorIcon::Text);
    let response = if elided {
        response.on_hover_text(cell.text)
    } else {
        response
    };
    events.clicked = response.clicked();
    events.double_clicked = response.double_clicked();
    egui::Popup::context_menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| events.edit = pick_menu(app, ui, cell, picked, &response));
    events
}

/// The right-button menu of a name.
fn pick_menu(
    app: &App,
    ui: &mut Ui,
    cell: &NameCell<'_>,
    picked: Option<&Picked>,
    response: &Response,
) -> Option<PickAction> {
    let s = app.text();
    let mut action = None;
    if let Some(picked) = picked {
        let shown: String = picked.text().chars().take(30).collect();
        ui.strong(format!("「{shown}」"));
        for (label, edit) in [
            (s.pick_remove, PickAction::Apply(Edit::Remove)),
            (s.pick_replace, PickAction::Replace),
            (s.pick_before, PickAction::Apply(Edit::RemoveBefore)),
            (s.pick_after, PickAction::Apply(Edit::RemoveAfter)),
            (s.pick_keep, PickAction::Apply(Edit::KeepOnly)),
        ] {
            if ui.button(label).clicked() {
                action = Some(edit);
                ui.close();
            }
        }
        ui.separator();
        for (how, label) in [
            (Generalize::SameText, s.pick_same_text),
            (Generalize::SamePlace, s.pick_same_place),
        ] {
            let choice = |ui: &mut Ui| ui.radio(app.pick_how == how, label);
            if theme::menu_choice(ui, choice).clicked() {
                action = Some(PickAction::How(how));
            }
        }
        ui.separator();
        for (all, label) in [(false, s.pick_ticked), (true, s.pick_all)] {
            let choice = |ui: &mut Ui| ui.radio(app.pick_all == all, label);
            if theme::menu_choice(ui, choice).clicked() {
                action = Some(PickAction::All(all));
            }
        }
    } else {
        let idle = app.busy.is_none();
        let edit = Button::new(s.edit_name).shortcut_text("F2");
        if ui.add_enabled(idle, edit).clicked() {
            action = Some(PickAction::Edit);
            ui.close();
        }
        if app.is_manual(cell.row) && ui.button(s.manual_clear_one).clicked() {
            action = Some(PickAction::Release);
            ui.close();
        }
        if !app.manual.is_empty() && ui.add_enabled(idle, Button::new(s.guess)).clicked() {
            action = Some(PickAction::Guess);
            ui.close();
        }
        ui.separator();
        let mut ticked = cell.ticked;
        let tick = egui::Checkbox::new(&mut ticked, s.tick);
        if theme::menu_choice(ui, |ui| ui.add_enabled(app.busy.is_none(), tick)).changed() {
            action = Some(PickAction::Tick);
            ui.close();
        }
        if ui.button(s.copy_name).clicked() {
            response.ctx.copy_text(cell.text.to_string());
            ui.close();
        }
        ui.separator();
        for (label, to) in [
            (s.row_up, Move::Up),
            (s.row_down, Move::Down),
            (s.row_top, Move::Top),
            (s.row_bottom, Move::Bottom),
        ] {
            if ui.button(label).clicked() {
                action = Some(PickAction::Move(to));
                ui.close();
            }
        }
        ui.separator();
        ui.set_max_width(240.0);
        ui.weak(s.pick_help);
    }
    action
}

/// How the typing of a name ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Typed {
    Keep,
    Cancel,
    /// Take it over and go on with the next row.
    Next,
}

/// The field in which a new name is typed, starting from the one shown.
fn name_field(
    ui: &mut Ui,
    s: &'static Strings,
    editing: &mut Editing,
    shown: Option<&str>,
    is_dir: bool,
) -> Option<Typed> {
    if editing.text.is_none() {
        editing.text = shown.map(str::to_string);
    }
    let text = editing.text.as_mut()?;
    let id = egui::Id::unique("new-name");
    let stem = split_name(text, is_dir).0.chars().count();
    let field = ui.add(
        TextEdit::singleline(text)
            .id(id)
            .margin(vec2(3.0, 1.0))
            .desired_width(f32::INFINITY),
    );
    field.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, s.edit_name));
    if !std::mem::replace(&mut editing.focused, true) {
        field.request_focus();
        // Everything but the extension is selected, as in Explorer.
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let range = CCursorRange::two(CCursor::new(0), CCursor::new(stem));
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), id);
        return None;
    }
    if field.has_focus() {
        return None;
    }
    let pressed = |key| ui.input(|i| i.key_pressed(key));
    Some(if pressed(Key::Escape) {
        Typed::Cancel
    } else if pressed(Key::Tab) {
        Typed::Next
    } else {
        Typed::Keep
    })
}

impl App {
    /// Types the name of the row clicked last, or else of the first one shown.
    pub(super) fn edit_current(&mut self) {
        let visible = visible_rows(self);
        let last = self.anchor.filter(|row| visible.contains(row));
        if let Some(row) = last.or(visible.first().copied()) {
            self.edit_name(row);
        }
    }
}

/// The grip at the left of a row. Near the edges of the list a drag scrolls it.
fn handle(ui: &mut Ui, s: &'static Strings, row: usize, enabled: bool) {
    let sense = if enabled {
        Sense::drag()
    } else {
        Sense::hover()
    };
    let size = vec2(ui.available_width(), ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let strong = enabled && (response.hovered() || response.dragged());
    icons::grip(ui, rect.center(), strong);
    if enabled {
        response.dnd_set_drag_payload(DraggedRow(row));
        response
            .on_hover_text(s.drag_row)
            .on_hover_cursor(egui::CursorIcon::Grab);
    }
}

/// Scrolls while a dragged row is held near the top or bottom of the list.
fn scroll_at_edges(ui: &Ui) {
    const EDGE: f32 = 26.0;
    let view = ui.clip_rect().y_range();
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    let speed = if pointer.y < view.min + EDGE {
        (view.min + EDGE - pointer.y).min(EDGE)
    } else if pointer.y > view.max - EDGE {
        -(pointer.y - view.max + EDGE).min(EDGE)
    } else {
        return;
    };
    ui.scroll_with_delta(vec2(0.0, speed * 0.5));
    ui.ctx().request_repaint();
}

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    if placeholder(app, ui) {
        return;
    }
    let s = app.text();
    let visible = visible_rows(app);
    if visible.is_empty() {
        ui.centered_and_justified(|ui| ui.weak(s.empty_filtered));
        return;
    }
    let ticked = visible.iter().filter(|&&i| app.rows[i].selected).count();
    let all = ticked == visible.len();
    let some = ticked > 0 && !all;
    let listed = app.folder.clone();
    let folder_column = listed.is_none() || app.settings.recursive;
    let idle = app.busy.is_none();
    let shift = ui.input(|i| i.modifiers.shift);
    let sort = app.sort;
    // Narrower than this and the table scrolls sideways.
    let others = other_width(folder_column, ui);
    let width = ui.available_width().max(others + 2.0 * NAME);
    let name = ((width - others) / 2.0).floor();
    let resized = (app.table_width - width).abs() > 1.0;
    app.table_width = width;

    let mut header_tick = None;
    let mut sort_by = None;
    let mut clicked = None;
    let mut open: Option<PathBuf> = None;
    let mut pick: Option<Picked> = None;
    let mut edit: Option<(usize, PickAction)> = None;
    let mut current = None;
    let mut editing = app.editing.take();
    let mut typed = None;
    let (held, released) = ui.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
    if !held && !released {
        app.ended_typing = false;
    }
    let dragging = egui::DragAndDrop::payload::<DraggedRow>(ui.ctx()).is_some();
    let mut scrolled = !dragging;
    let mut moved: Option<(usize, usize)> = None;

    egui::ScrollArea::horizontal()
        .auto_shrink(false)
        .show(ui, |ui| {
            // Inside a sideways scroll area the width is otherwise unlimited.
            ui.set_max_width(width);
            // Text that can be selected would swallow clicks meant for the row.
            ui.style_mut().interaction.selectable_labels = false;
            let across = ui.clip_rect().x_range();

            let mut table = TableBuilder::new(ui)
                .id_salt(("items", folder_column))
                .striped(true)
                .resizable(true)
                .auto_shrink(false)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(HANDLE))
                .column(Column::exact(CHECK))
                .column(Column::initial(name).at_least(NAME).clip(true))
                .column(Column::initial(name).at_least(NAME).clip(true))
                .column(Column::initial(STATUS).at_least(60.0).clip(true));
            if folder_column {
                table = table.column(Column::initial(FOLDER).at_least(60.0).clip(true));
            }
            let table = table
                .column(Column::initial(SIZE).at_least(50.0).clip(true))
                .column(Column::remainder().at_least(MODIFIED).clip(true));
            if resized {
                // Share the new width out again.
                table.reset();
            }
            // A name about to be typed has to be in sight.
            let start = editing.as_ref().filter(|e| !e.focused).map(|e| e.row);
            let table = match start.and_then(|row| visible.iter().position(|&i| i == row)) {
                Some(at) => table.scroll_to_row(at, None),
                None => table,
            };

            table
                .header(ROW + 2.0, |mut header| {
                    header.col(|_| {});
                    header.col(|ui| {
                        let mut value = all;
                        let box_ = egui::Checkbox::without_text(&mut value).indeterminate(some);
                        let response = ui.add_enabled(idle, box_);
                        response.widget_info(|| {
                            WidgetInfo::selected(Role::CheckBox, idle, all, s.select_all)
                        });
                        if response.on_hover_text(s.select_all).clicked() {
                            header_tick = Some(!all);
                        }
                    });
                    let mut sorted = |ui: &mut Ui, label, key| {
                        if title(ui, label, key, sort) {
                            sort_by = Some(key);
                        }
                    };
                    header.col(|ui| sorted(ui, s.column_original, SortKey::Name));
                    header.col(|ui| {
                        ui.strong(s.column_new).on_hover_text(s.edit_name_help);
                    });
                    header.col(|ui| {
                        ui.strong(s.column_status);
                    });
                    if folder_column {
                        header.col(|ui| sorted(ui, s.column_folder, SortKey::Folder));
                    }
                    header.col(|ui| sorted(ui, s.column_size, SortKey::Size));
                    header.col(|ui| sorted(ui, s.column_modified, SortKey::Modified));
                })
                .body(|body| {
                    body.rows(ROW, visible.len(), |mut table_row| {
                        let index = visible[table_row.index()];
                        let row = &app.rows[index];
                        let planned = entry(app, index).filter(|_| row.selected);
                        let marking = Marking {
                            error: planned
                                .and_then(PlanEntry::severity)
                                .filter(|&severity| severity >= Severity::Warning)
                                .map(|severity| severity == Severity::Error),
                            across,
                        };

                        let (removed, added) = planned
                            .filter(|e| e.changed())
                            .map(|e| changed_spans(&row.item.name, &e.new_name))
                            .unwrap_or_default();
                        let mut on_name = (false, false);
                        let mut took = |events: NameEvents, in_new: bool| {
                            if in_new && events.double_clicked {
                                edit = Some((index, PickAction::Edit));
                            } else if in_new && events.clicked && !shift {
                                // Not a tick: this may become a double click.
                                current = Some(index);
                            } else {
                                on_name.0 |= events.clicked;
                                on_name.1 |= events.double_clicked;
                            }
                            if events.picked.is_some() {
                                pick = events.picked;
                            }
                            if let Some(action) = events.edit {
                                edit = Some((index, action));
                            }
                        };

                        cell(&mut table_row, marking, |ui| {
                            handle(ui, s, index, idle);
                            if !std::mem::replace(&mut scrolled, true) {
                                scroll_at_edges(ui);
                            }
                        });
                        cell(&mut table_row, marking, |ui| {
                            let mut value = row.selected;
                            let response =
                                ui.add_enabled(idle, egui::Checkbox::without_text(&mut value));
                            response.widget_info(|| {
                                WidgetInfo::selected(
                                    Role::CheckBox,
                                    idle,
                                    row.selected,
                                    tick_label(s, &row.item.name),
                                )
                            });
                            if response.changed() {
                                clicked = Some(index);
                            }
                        });
                        cell(&mut table_row, marking, |ui| {
                            let (square, _) =
                                ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            let kind = if row.item.is_dir {
                                Icon::Folder
                            } else {
                                Icon::File
                            };
                            let hidden = row.item.is_hidden();
                            icons::paint(ui.painter(), square, kind, row.item.is_link, hidden);
                            let colour = if row.selected {
                                ui.visuals().text_color()
                            } else {
                                ui.visuals().weak_text_color()
                            };
                            let cell = NameCell {
                                text: &row.item.name,
                                colour,
                                spans: &removed,
                                mark: theme::Mark::Removed,
                                row: index,
                                in_new: false,
                                ticked: row.selected,
                            };
                            took(name_cell(app, ui, &cell), false);
                        });
                        cell(&mut table_row, marking, |ui| {
                            if let Some(editing) = editing.as_mut().filter(|e| e.row == index) {
                                let shown = planned.map(|e| e.new_name.as_str());
                                typed = name_field(ui, s, editing, shown, row.item.is_dir);
                                return;
                            }
                            let Some(e) = planned else {
                                return;
                            };
                            if app.is_manual(index) {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                icons::pencil(ui, s.manual_mark);
                            }
                            let colour = if marking.error == Some(true) {
                                ui.visuals().error_fg_color
                            } else if e.changed() {
                                ui.visuals().strong_text_color()
                            } else {
                                ui.visuals().weak_text_color()
                            };
                            let cell = NameCell {
                                text: &e.new_name,
                                colour,
                                spans: &added,
                                mark: theme::Mark::Added,
                                row: index,
                                in_new: true,
                                ticked: row.selected,
                            };
                            took(name_cell(app, ui, &cell), true);
                        });
                        cell(&mut table_row, marking, |ui| {
                            status(app, s, ui, row.selected, planned);
                        });
                        if folder_column {
                            cell(&mut table_row, marking, |ui| {
                                let text = location(listed.as_deref(), row.item.parent());
                                ui.add(egui::Label::new(RichText::new(text).weak()).truncate());
                            });
                        }
                        cell(&mut table_row, marking, |ui| {
                            if !row.item.is_dir {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.weak(size_text(row.item.size));
                                });
                            }
                        });
                        cell(&mut table_row, marking, |ui| {
                            ui.weak(file_time(row.item.modified));
                        });

                        let response = table_row.response();
                        if let Some(held) = response.dnd_hover_payload::<DraggedRow>()
                            && let Some(pointer) = response.ctx.pointer_latest_pos()
                        {
                            let below = pointer.y > response.rect.center().y;
                            let y = if below {
                                response.rect.bottom()
                            } else {
                                response.rect.top()
                            };
                            let clip = Rect::from_x_y_ranges(across, y - 2.0..=y + 2.0);
                            let layer = response.layer_id;
                            egui::Painter::new(response.ctx.clone(), layer, clip).hline(
                                across,
                                y,
                                egui::Stroke::new(2.0, theme::ACCENT),
                            );
                            if response.dnd_release_payload::<DraggedRow>().is_some() {
                                // Behind the row above means before the next
                                // one shown, also when rows are filtered out.
                                moved = Some((held.0, index + usize::from(below)));
                            }
                        }
                        let twice = response.double_clicked() || on_name.1;
                        if twice && row.item.is_dir && !row.item.is_link {
                            open = Some(row.item.path.clone());
                        }
                        if response.clicked() || on_name.0 {
                            clicked = Some(index);
                        }
                    });
                });
        });

    app.editing = editing;
    if let Some(typed) = typed {
        app.ended_typing = held;
        let row = app.editing.as_ref().map(|e| e.row);
        app.finish_edit(typed != Typed::Cancel);
        let at = visible.iter().position(|&i| Some(i) == row);
        if typed == Typed::Next
            && let Some(&next) = at.and_then(|at| visible.get(at + 1))
        {
            app.edit_name(next);
        }
    }
    if let Some(value) = header_tick {
        app.tick(&visible, value);
    }
    if let Some(picked) = pick {
        app.picked = Some(picked).filter(|p| !p.range.is_empty());
    }
    if let Some((index, action)) = edit {
        match action {
            PickAction::How(how) => app.pick_how = how,
            PickAction::All(all) => app.pick_all = all,
            PickAction::Tick => clicked = Some(index),
            PickAction::Edit => app.edit_name(index),
            PickAction::Release => app.set_name(index, ""),
            PickAction::Guess => app.request_guess(),
            PickAction::Move(to) => {
                let at = visible.iter().position(|&i| i == index);
                let neighbour = |step: isize| {
                    at.and_then(|at| at.checked_add_signed(step))
                        .and_then(|at| visible.get(at))
                        .copied()
                };
                moved = match to {
                    Move::Up => neighbour(-1).map(|i| (index, i)),
                    Move::Down => neighbour(1).map(|i| (index, i + 1)),
                    Move::Top => Some((index, 0)),
                    Move::Bottom => Some((index, app.rows.len())),
                };
            }
            PickAction::Apply(edit) => {
                if let Some(picked) = app.picked.take() {
                    app.apply_pick(&picked, &edit);
                }
            }
            PickAction::Replace => {
                if let Some(picked) = app.picked.take() {
                    app.dialog = Some(Dialog::ReplacePicked {
                        picked,
                        with: String::new(),
                    });
                }
            }
        }
    }
    if app.ended_typing {
        (clicked, current) = (None, None);
    }
    if let Some(index) = current {
        app.picked = None;
        app.anchor = Some(index);
    }
    if let Some(index) = clicked
        && idle
    {
        // The first click only lets go of the selected text.
        if app.picked.take().is_none() {
            click_row(app, &visible, index, shift);
        }
    }
    if let Some((from, before)) = moved {
        app.move_row(from, before);
    }
    if let Some(key) = sort_by {
        app.sort_by(key);
    }
    if let Some(folder) = open {
        // The two clicks of a double click cancel each other out.
        app.open_folder(folder);
    }
}

/// A click toggles the row. With Shift, every row from the last one clicked
/// takes that row's tick.
fn click_row(app: &mut App, visible: &[usize], index: usize, shift: bool) {
    let position = |row| visible.iter().position(|&i| i == row);
    if shift
        && let Some(anchor) = app.anchor
        && let (Some(a), Some(b)) = (position(anchor), position(index))
    {
        let value = app.rows[anchor].selected;
        app.tick(&visible[a.min(b)..=a.max(b)], value);
    } else {
        let value = !app.rows[index].selected;
        app.tick(&[index], value);
        app.anchor = Some(index);
    }
}

fn status(
    app: &App,
    s: &'static Strings,
    ui: &mut Ui,
    selected: bool,
    planned: Option<&PlanEntry>,
) {
    if !selected {
        ui.weak(s.skipped);
        return;
    }
    let Some(entry) = planned else {
        if app.rule_error.is_some() {
            ui.colored_label(ui.visuals().error_fg_color, s.rule_error);
        } else {
            ui.weak(s.computing);
        }
        return;
    };
    if entry.issues.is_empty() {
        if entry.changed() {
            ui.label(s.ready);
        } else {
            ui.weak(s.unchanged);
        }
        return;
    }
    let colour = match entry.severity() {
        Some(Severity::Error) => ui.visuals().error_fg_color,
        Some(Severity::Warning) => ui.visuals().warn_fg_color,
        _ => ui.visuals().text_color(),
    };
    let mut issues: Vec<_> = entry.issues.iter().collect();
    issues.sort_by_key(|i| std::cmp::Reverse(i.severity()));
    let message = issues
        .iter()
        .map(|i| issue_text(app.language(), i))
        .collect::<Vec<_>>()
        .join("、");
    let label = egui::Label::new(RichText::new(&message).color(colour)).truncate();
    ui.add(label).on_hover_text(message);
}
