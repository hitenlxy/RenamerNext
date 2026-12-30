//! The block editor: the new name as a row of blocks to click, drag and set.

use egui::accesskit::Role;
use egui::{
    Align2, Color32, ComboBox, CornerRadius, DragAndDrop, DragValue, Id, LayerId, Order, Pos2,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, vec2,
};
use jiff::civil::DateTime;
use rn_core::{
    Action as RuleAction, Block, Counter, CounterStyle, DEFAULT_DATE_FORMAT, DateSource, ExifData,
    ExifField, Id3Data, Id3Field, ImageField, Metadata, NameInput, Numbering, Pipeline,
    TemplateError, is_valid_date_format,
};

use crate::app::App;
use crate::blocks::template_rule;
use crate::describe::{block_help, block_text};
use crate::i18n::Strings;
use crate::theme;
use crate::ui::{icons, rules};

/// What is being dragged: one of the offered blocks, or one already in use.
#[derive(Clone)]
enum Dragged {
    New(Block),
    Placed(usize),
}

const CHIP: f32 = 24.0;

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let s = app.text();
    let at = template_rule(&app.rules, app.blocks.rule);
    ui.add_space(3.0);
    header(app, ui, at);
    let source = match at.map(|at| &app.rules[at].action) {
        Some(RuleAction::Template { template, .. }) => template.clone(),
        _ => String::new(),
    };
    let blocks = match app.blocks.blocks_of(&source) {
        Ok(blocks) => blocks,
        Err(error) => {
            repair(app, ui, at, source, &error);
            return;
        }
    };
    let mut edited = blocks.clone();
    arrangement(app, ui, &mut edited);
    let mut numbering = Numbering::default();
    if let Some(RuleAction::Template { numbering: n, .. }) = at.map(|at| &app.rules[at].action) {
        numbering = *n;
    }
    let before = numbering;
    ui.add_space(2.0);
    // The settings come last, so that nothing to click moves when they grow.
    palette(app, ui, &mut edited);
    ui.add_space(2.0);
    settings(app, ui, &mut edited, &mut numbering);
    ui.add_space(4.0);

    if edited != blocks {
        app.blocks.store(&mut app.rules, edited);
        app.touch();
    }
    if numbering != before
        && let Some(at) = template_rule(&app.rules, app.blocks.rule)
        && let RuleAction::Template { numbering: n, .. } = &mut app.rules[at].action
    {
        *n = numbering;
        app.touch();
    }
    if app
        .preview
        .as_ref()
        .is_none_or(|p| p.plan.entries.is_empty())
    {
        ui.weak(s.blocks_sample_help);
    }
}

/// A template typed by hand that cannot be shown as blocks.
fn repair(
    app: &mut App,
    ui: &mut Ui,
    at: Option<usize>,
    mut source: String,
    error: &TemplateError,
) {
    let s = app.text();
    ui.colored_label(
        ui.visuals().error_fg_color,
        format!("{}：{}", s.rule_error, rules::template_error(s, error)),
    );
    let field = ui.add(TextEdit::singleline(&mut source).desired_width(f32::INFINITY));
    if field.changed()
        && let Some(at) = at
        && let RuleAction::Template { template, .. } = &mut app.rules[at].action
    {
        *template = source;
        app.touch();
    }
}

fn header(app: &mut App, ui: &mut Ui, at: Option<usize>) {
    let s = app.text();
    ui.horizontal(|ui| {
        match at {
            Some(at) => {
                let mut on = app.rules[at].enabled;
                if ui
                    .checkbox(&mut on, RichText::new(s.blocks).strong())
                    .changed()
                {
                    app.rules[at].enabled = on;
                    app.touch();
                }
            }
            None => {
                ui.strong(s.blocks);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let close = ui.add(egui::Button::new("✖").small());
            icons::name(&close, true, s.blocks_close);
            if close.on_hover_text(s.blocks_close).clicked() {
                app.settings.show_blocks = false;
                app.save_settings();
            }
            if ui
                .add_enabled(at.is_some(), egui::Button::new(s.blocks_clear).small())
                .clicked()
            {
                app.blocks.select(None);
                app.blocks.store(&mut app.rules, Vec::new());
                app.touch();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                sample(app, ui);
            });
        });
    });
}

/// One name before and after, live.
fn sample(app: &App, ui: &mut Ui) {
    let s = app.text();
    if let Some(error) = &app.rule_error {
        let text = rules::describe_error(s, error);
        let label = RichText::new(text).color(ui.visuals().error_fg_color);
        ui.add(egui::Label::new(label).truncate());
        return;
    }
    let planned = app.preview.as_ref().and_then(|p| {
        let entries = &p.plan.entries;
        entries.iter().find(|e| e.changed()).or(entries.first())
    });
    let job = match planned {
        Some(entry) => theme::before_after(ui, &entry.item.name, &entry.new_name),
        None => match example(app) {
            Some((old, new)) => theme::before_after(ui, &old, &new),
            None => return,
        },
    };
    ui.add(egui::Label::new(job).truncate());
}

/// What the rules make of an invented photo, while no file is listed.
fn example(app: &App) -> Option<(String, String)> {
    let s = app.text();
    let date = DateTime::new(2026, 12, 26, 14, 30, 5, 0).ok();
    let meta = Metadata {
        size: 3_145_728,
        modified: date,
        created: date,
        exif: Some(ExifData {
            taken: date,
            make: Some("Camera".into()),
            model: Some("X100".into()),
            width: Some(4000),
            height: Some(3000),
        }),
        id3: Some(Id3Data {
            title: Some(s.example_song.into()),
            artist: Some(s.example_artist.into()),
            album: Some(s.example_album.into()),
            album_artist: Some(s.example_artist.into()),
            genre: Some("Pop".into()),
            year: Some(2026),
            track: Some(3),
        }),
        image: Some((4000, 3000)),
    };
    let old = "IMG_3821.jpg";
    let input = NameInput {
        name: old,
        is_dir: false,
        parents: &[s.example_folder.to_string(), s.pictures.to_string()],
        folder: 0,
        meta: &meta,
    };
    let new = Pipeline::compile(&app.rules).ok()?.apply(&input, 0).ok()?;
    Some((old.to_string(), new))
}

/// Background, outline and text of a block, by what it stands for.
fn colours(ui: &Ui, block: &Block) -> (Color32, Color32) {
    let hue = match block {
        Block::Text(_) => Color32::from_rgb(120, 128, 140),
        Block::Name | Block::Original | Block::Extension => Color32::from_rgb(37, 99, 190),
        Block::Parent(_) => Color32::from_rgb(196, 138, 24),
        Block::Date(..) => Color32::from_rgb(38, 134, 84),
        Block::Counter(_) => Color32::from_rgb(200, 88, 32),
        Block::Blank { .. } => Color32::from_rgb(190, 48, 96),
        _ => Color32::from_rgb(130, 80, 180),
    };
    let base = if ui.visuals().dark_mode {
        Color32::from_gray(30)
    } else {
        Color32::WHITE
    };
    (base.lerp_to_gamma(hue, 0.16), hue)
}

fn paint_chip(ui: &Ui, painter: &egui::Painter, rect: Rect, block: &Block, text: &str, on: bool) {
    let (fill, line) = colours(ui, block);
    let width = if on { 2.0 } else { 1.0 };
    painter.rect(
        rect,
        CornerRadius::same(6),
        fill,
        Stroke::new(width, line),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    );
}

/// A block that can be clicked and dragged.
fn chip(app: &App, ui: &mut Ui, block: &Block, on: bool, name: &str, drag: Dragged) -> Response {
    let text = block_text(app.language(), block);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let colour = ui.visuals().text_color();
    let width = ui
        .painter()
        .layout_no_wrap(text.clone(), font, colour)
        .size()
        .x
        .clamp(8.0, 260.0);
    let size = vec2(width + 14.0, CHIP);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let label = format!("{name}{text}");
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &label));
    response.dnd_set_drag_payload(drag);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint_chip(ui, &painter, rect, block, &text, on || response.hovered());
    if response.dragged()
        && DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx())
        && let Some(pointer) = ui.ctx().pointer_latest_pos()
    {
        // The block follows the pointer until it is let go.
        let layer = LayerId::new(Order::Tooltip, Id::unique("dragged-block"));
        let floating = Rect::from_center_size(pointer, size);
        paint_chip(
            ui,
            &ui.ctx().layer_painter(layer),
            floating,
            block,
            &text,
            true,
        );
    }
    response.on_hover_text(block_help(app.text(), block))
}

/// How many of the blocks lie before the pointer, reading in lines.
fn insertion(rects: &[Rect], pointer: Pos2) -> usize {
    rects
        .iter()
        .take_while(|r| {
            r.bottom() < pointer.y || (r.top() <= pointer.y && r.center().x < pointer.x)
        })
        .count()
}

fn arrangement(app: &mut App, ui: &mut Ui, blocks: &mut Vec<Block>) {
    let s = app.text();
    let dragging = DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx());
    let mut selected = app.blocks.selected.filter(|&i| i < blocks.len());
    let mut rects = Vec::new();
    let line = if dragging {
        Stroke::new(1.5, theme::ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    let frame = egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(line)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(6, 5));
    let area = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(CHIP);
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                if blocks.is_empty() {
                    ui.weak(s.blocks_empty);
                }
                for (i, block) in blocks.iter().enumerate() {
                    let on = selected == Some(i);
                    let name = format!("{} {}: ", s.block, i + 1);
                    let response = ui
                        .push_id(i, |ui| chip(app, ui, block, on, &name, Dragged::Placed(i)))
                        .inner;
                    rects.push(response.rect);
                    if response.clicked() {
                        selected = (!on).then_some(i);
                        app.blocks.focus = !on;
                    }
                }
            });
        })
        .response;
    let area = ui.interact(area.rect.expand(4.0), Id::unique("blocks"), Sense::hover());
    if dragging
        && area.contains_pointer()
        && let Some(pointer) = ui.ctx().pointer_latest_pos()
    {
        let place = insertion(&rects, pointer);
        let edge = match rects.get(place) {
            Some(next) => Some((next.left() - 3.0, next.y_range())),
            None => rects
                .last()
                .map(|last| (last.right() + 3.0, last.y_range())),
        };
        if let Some((x, range)) = edge {
            ui.painter()
                .vline(x, range, Stroke::new(3.0, theme::ACCENT));
        }
        if let Some(dropped) = area.dnd_release_payload::<Dragged>() {
            match &*dropped {
                Dragged::New(block) => {
                    blocks.insert(place, block.clone());
                    selected = Some(place);
                    app.blocks.focus = true;
                }
                Dragged::Placed(from) if *from < blocks.len() => {
                    let block = blocks.remove(*from);
                    let place = if place > *from { place - 1 } else { place };
                    blocks.insert(place, block);
                    selected = Some(place);
                }
                Dragged::Placed(_) => {}
            }
        }
    }
    app.blocks.select(selected);
}

/// The blocks on offer. A click adds one after the selected block.
fn palette(app: &mut App, ui: &mut Ui, blocks: &mut Vec<Block>) {
    let s = app.text();
    let text = |t: &str| Block::Text(t.into());
    let date = |source| Block::Date(source, DEFAULT_DATE_FORMAT.into());
    let counter = |style, width| {
        Block::Counter(Counter {
            style,
            width,
            ..Counter::default()
        })
    };
    let direct = [
        text(""),
        text("_"),
        text("-"),
        text(" "),
        Block::Name,
        Block::Original,
        Block::Extension,
        Block::Parent(1),
        Block::Parent(2),
        date(DateSource::Taken),
        date(DateSource::Modified),
        date(DateSource::Created),
        counter(CounterStyle::Digits, 3),
        counter(CounterStyle::Upper, 1),
    ];
    let pictures = vec![
        Block::Image(ImageField::Size),
        Block::Image(ImageField::Width),
        Block::Image(ImageField::Height),
        date(DateSource::ExifTaken),
        Block::Exif(ExifField::Make),
        Block::Exif(ExifField::Model),
        Block::Size,
    ];
    let music = vec![
        Block::Id3(Id3Field::Title),
        Block::Id3(Id3Field::Artist),
        Block::Id3(Id3Field::Album),
        Block::Id3(Id3Field::AlbumArtist),
        Block::Track(2),
        Block::Id3(Id3Field::Year),
        Block::Id3(Id3Field::Genre),
    ];
    let mut added = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        ui.weak(s.blocks_add);
        for block in direct {
            let name = format!("{} ", s.blocks_add);
            let dragged = Dragged::New(block.clone());
            if chip(app, ui, &block, false, &name, dragged).clicked() {
                added = Some(block);
            }
        }
        for (label, blocks) in [(s.blocks_pictures, pictures), (s.blocks_music, music)] {
            ui.menu_button(format!("{label} ⏷"), |ui| {
                for block in blocks {
                    let text = block_text(app.language(), &block);
                    let button = ui.button(text).on_hover_text(block_help(s, &block));
                    if button.clicked() {
                        added = Some(block);
                        ui.close();
                    }
                }
            });
        }
    });
    if let Some(block) = added {
        let at = app.blocks.selected.map_or(blocks.len(), |i| i + 1);
        blocks.insert(at.min(blocks.len()), block);
        app.blocks.select(Some(at));
        app.blocks.focus = true;
    }
}

/// A small field with its label before it.
fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let label = ui.label(label);
    let response = add(ui);
    ui.add_space(4.0);
    response.labelled_by(label.id)
}

fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, value: &mut T, options: &[(T, &str)]) {
    let current = options
        .iter()
        .find(|(v, _)| v == value)
        .map_or("", |(_, name)| name);
    field(ui, label, |ui| {
        ComboBox::from_id_salt(label)
            .selected_text(current)
            .width(70.0)
            .show_ui(ui, |ui| {
                for (option, name) in options {
                    ui.selectable_value(value, *option, *name);
                }
            })
            .response
    });
}

/// What can be set about the selected block, and moving or removing it.
fn settings(app: &mut App, ui: &mut Ui, blocks: &mut Vec<Block>, numbering: &mut Numbering) {
    let s = app.text();
    let Some(at) = app.blocks.selected.filter(|&i| i < blocks.len()) else {
        ui.horizontal(|ui| {
            ui.set_min_height(CHIP);
            ui.weak(s.blocks_help);
        });
        return;
    };
    let mut to = None;
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.set_min_height(CHIP);
        let mut small = |enabled: bool, glyph: &str, name: &str| {
            let button = ui.add_enabled(enabled, egui::Button::new(glyph).small());
            icons::name(&button, enabled, name);
            button.on_hover_text(name).clicked()
        };
        if small(at > 0, "⏴", s.block_left) {
            to = Some(at - 1);
        }
        if small(at + 1 < blocks.len(), "⏵", s.block_right) {
            to = Some(at + 1);
        }
        remove = small(true, "✖", s.block_remove);
        ui.separator();
        let focus = std::mem::take(&mut app.blocks.focus);
        let text_field = |ui: &mut Ui, label: &str, value: &mut String, width: f32| {
            let field = field(ui, label, |ui| {
                ui.add(TextEdit::singleline(value).desired_width(width))
            });
            if focus {
                field.request_focus();
            }
        };
        match &mut blocks[at] {
            Block::Text(text) => text_field(ui, s.group_text, text, 180.0),
            Block::Blank { label, value } => text_field(ui, label, value, 180.0),
            Block::Parent(level) => {
                field(ui, s.block_level, |ui| {
                    ui.add(DragValue::new(level).range(1..=16).speed(0.05))
                });
            }
            Block::Track(width) => {
                field(ui, s.padding, |ui| {
                    ui.add(DragValue::new(width).range(1..=6).speed(0.05))
                });
            }
            Block::Date(_, format) => date_settings(app, ui, format),
            Block::Counter(counter) => counter_settings(s, ui, counter),
            block => {
                ui.weak(block_help(s, block));
            }
        }
    });
    if let Block::Counter(_) = &blocks[at] {
        ui.horizontal(|ui| {
            ui.set_min_height(CHIP);
            order_settings(s, ui, numbering);
        });
    }
    if let Some(to) = to {
        blocks.swap(at, to);
        app.blocks.select(Some(to));
    }
    if remove {
        blocks.remove(at);
        app.blocks.select(None);
    }
}

/// Formats offered for dates, shown as they come out.
const DATE_FORMATS: [&str; 9] = [
    "%Y%m%d",
    "%Y-%m-%d",
    "%Y_%m_%d",
    "%Y年%m月%d日",
    "%y%m%d",
    "%Y-%m",
    "%Y",
    "%Y%m%d_%H%M%S",
    "%H%M%S",
];

fn date_settings(app: &mut App, ui: &mut Ui, format: &mut String) {
    let s = app.text();
    let sample = DateTime::new(2026, 12, 26, 14, 30, 5, 0).unwrap_or_default();
    let shown = |format: &str| jiff::fmt::strtime::format(format, sample).unwrap_or_default();
    field(ui, s.block_format, |ui| {
        ComboBox::from_id_salt("date-format")
            .selected_text(shown(format))
            .width(150.0)
            .show_ui(ui, |ui| {
                for option in DATE_FORMATS {
                    let on = format == option;
                    if ui.selectable_label(on, shown(option)).clicked() {
                        *format = option.to_string();
                        app.blocks.draft = None;
                    }
                }
            })
            .response
    });
    let mut text = app.blocks.draft.clone().unwrap_or_else(|| format.clone());
    let typed = field(ui, s.block_custom, |ui| {
        ui.add(TextEdit::singleline(&mut text).desired_width(120.0))
    });
    if typed.changed() {
        if !text.is_empty() && is_valid_date_format(&text) {
            *format = text;
            app.blocks.draft = None;
        } else {
            app.blocks.draft = Some(text);
        }
    }
    if app.blocks.draft.is_some() {
        ui.colored_label(ui.visuals().error_fg_color, s.block_bad_format);
    } else {
        typed.on_hover_text(s.block_format_help);
    }
}

fn counter_settings(s: &'static Strings, ui: &mut Ui, counter: &mut Counter) {
    choice(
        ui,
        s.counter_style,
        &mut counter.style,
        &[
            (CounterStyle::Digits, "001"),
            (CounterStyle::Lower, "a, b, c"),
            (CounterStyle::Upper, "A, B, C"),
        ],
    );
    if counter.style == CounterStyle::Digits {
        field(ui, s.padding, |ui| {
            ui.add(DragValue::new(&mut counter.width).range(1..=12).speed(0.05))
        });
    }
    let first = match counter.style {
        CounterStyle::Digits => -1_000_000_000,
        _ => 1,
    };
    field(ui, s.start_at, |ui| {
        ui.add(DragValue::new(&mut counter.start).range(first..=1_000_000_000))
    });
    field(ui, s.step, |ui| {
        ui.add(DragValue::new(&mut counter.step).range(-1_000_000..=1_000_000))
    });
    ui.checkbox(&mut counter.per_folder, s.per_folder);
}

/// These are the same for every counter of the template.
fn order_settings(s: &'static Strings, ui: &mut Ui, numbering: &mut Numbering) {
    choice(
        ui,
        s.number_order,
        &mut numbering.order,
        &rules::number_orders(s),
    );
    ui.checkbox(&mut numbering.descending, s.number_descending);
    ui.add_space(4.0);
    choice(
        ui,
        s.number_existing,
        &mut numbering.existing,
        &rules::existing_numbers(s),
    );
    // Room for a hint only where the window is wide enough.
    ui.add(egui::Label::new(RichText::new(s.number_ticked_only).weak()).truncate());
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn a_block_goes_where_the_pointer_is() {
        let chip = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(40.0, 20.0));
        // Two lines of two.
        let rects = [
            chip(0.0, 0.0),
            chip(50.0, 0.0),
            chip(0.0, 30.0),
            chip(50.0, 30.0),
        ];
        assert_eq!(insertion(&rects, pos2(5.0, 10.0)), 0);
        assert_eq!(insertion(&rects, pos2(35.0, 10.0)), 1);
        assert_eq!(insertion(&rects, pos2(200.0, 10.0)), 2);
        assert_eq!(insertion(&rects, pos2(5.0, 40.0)), 2);
        assert_eq!(insertion(&rects, pos2(200.0, 40.0)), 4);
        assert_eq!(insertion(&[], pos2(0.0, 0.0)), 0);
    }
}
