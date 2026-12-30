//! The folder tree on the left.

use std::path::PathBuf;

use egui::accesskit::Role;
use egui::{Align, Rect, Sense, TextStyle, WidgetInfo, pos2, vec2};

use crate::app::App;
use crate::i18n::Strings;
use crate::tree::{Line, Node, PlaceKind};
use crate::ui::icons::{self, Icon};

const ROW: f32 = 20.0;
const INDENT: f32 = 14.0;

fn name(s: &'static Strings, node: &Node) -> String {
    use rn_fs::KnownFolder as K;
    match node.place {
        Some(PlaceKind::Known(folder)) => match folder {
            K::Desktop => s.desktop,
            K::Downloads => s.downloads,
            K::Documents => s.documents,
            K::Pictures => s.pictures,
            K::Music => s.music,
            K::Videos => s.videos,
        }
        .to_string(),
        Some(PlaceKind::Home) => s.home.to_string(),
        Some(PlaceKind::Drive) => format!("{} {}", s.drive, node.path.display())
            .trim_end_matches('\\')
            .to_string(),
        None => node.name.clone(),
    }
}

enum Click {
    Open(usize, PathBuf),
    Toggle(usize, PathBuf),
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    let s = app.text();
    let lines = app.tree.lines(app.settings.include_hidden);
    let idle = app.busy.is_none();
    let mut click = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .auto_shrink(false)
        .show_rows(ui, ROW, lines.len(), |ui, range| {
            if app.tree.scroll_pending
                && let Some(at) = lines
                    .iter()
                    .position(|l| matches!(l, Line::Folder(n) if n.selected))
            {
                let top = ui.cursor().top() + (at as f32 - range.start as f32) * ROW;
                let left = ui.cursor().left();
                let rect = Rect::from_min_size(pos2(left, top), vec2(1.0, ROW));
                ui.scroll_to_rect(rect, Some(Align::Center));
                // Folders still arriving above would push it down again.
                app.tree.scroll_pending = lines[..at]
                    .iter()
                    .any(|l| matches!(l, Line::Loading { .. }));
            }
            for line in &lines[range] {
                match line {
                    Line::Folder(node) => {
                        if let Some(c) = row(ui, s, node, idle) {
                            click = Some(c);
                        }
                    }
                    Line::Loading { depth } => note(ui, *depth, "…"),
                    Line::Failed { depth, message } => note(ui, *depth, message),
                }
            }
        });
    match click {
        Some(Click::Open(root, path)) => app.open_node(root, path),
        Some(Click::Toggle(root, path)) => app.toggle_node(root, &path),
        None => {}
    }
}

fn note(ui: &mut egui::Ui, depth: usize, text: &str) {
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.add_space(depth as f32 * INDENT + INDENT);
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).extend());
    });
}

fn row(ui: &mut egui::Ui, s: &'static Strings, node: &Node, idle: bool) -> Option<Click> {
    let label = name(s, node);
    let indent = node.depth as f32 * INDENT;
    let visuals = ui.visuals();
    let colour = if node.hidden || node.is_link {
        visuals.weak_text_color()
    } else {
        visuals.text_color()
    };
    let font = TextStyle::Body.resolve(ui.style());
    let text = ui.painter().layout_no_wrap(label.clone(), font, colour);
    let needed = indent + INDENT + 2.0 + 16.0 + 4.0 + text.size().x + 8.0;
    let width = needed.max(ui.available_width());
    let sense = if idle { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, ROW), sense);
    response.widget_info(|| WidgetInfo::selected(Role::Button, idle, node.selected, &label));
    if node.is_link {
        response = response.on_hover_text(s.link_not_entered);
    }

    let visuals = ui.visuals();
    if node.selected {
        ui.painter()
            .rect_filled(rect, 0.0, visuals.selection.bg_fill);
    } else if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }

    let mut click = None;
    let triangle = Rect::from_min_size(rect.min + vec2(indent, 0.0), vec2(INDENT, ROW));
    if node.expandable {
        let toggle = ui.interact(triangle, response.id.with("toggle"), sense);
        let verb = if node.open { s.collapse } else { s.expand };
        toggle.widget_info(|| WidgetInfo::labeled(Role::Button, idle, format!("{verb} {label}")));
        let colour = if toggle.hovered() {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        icons::triangle(ui.painter(), triangle, node.open, colour);
        if toggle.clicked() || response.double_clicked() {
            click = Some(Click::Toggle(node.root, node.path.clone()));
        }
    }
    let icon = node.place.map_or(Icon::Folder, Icon::of_place);
    let square = Rect::from_min_size(
        pos2(triangle.right() + 2.0, rect.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    icons::paint(ui.painter(), square, icon, node.is_link, node.hidden);
    let at = pos2(square.right() + 4.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, colour);

    if response.clicked() && !response.double_clicked() {
        click = Some(Click::Open(node.root, node.path.clone()));
    }
    click
}
