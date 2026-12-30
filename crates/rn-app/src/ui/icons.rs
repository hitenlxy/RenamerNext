//! Renamer Next's own small icons, painted so that they stay sharp at any
//! display scaling and need no font or image files.

use egui::accesskit::Role;
use egui::{
    Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use rn_fs::KnownFolder;

use crate::theme::ACCENT;
use crate::tree::PlaceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    Folder,
    File,
    Drive,
    Desktop,
    Download,
    Document,
    Picture,
    Music,
    Video,
    Home,
}

impl Icon {
    pub fn of_place(kind: PlaceKind) -> Icon {
        match kind {
            PlaceKind::Known(KnownFolder::Desktop) => Icon::Desktop,
            PlaceKind::Known(KnownFolder::Downloads) => Icon::Download,
            PlaceKind::Known(KnownFolder::Documents) => Icon::Document,
            PlaceKind::Known(KnownFolder::Pictures) => Icon::Picture,
            PlaceKind::Known(KnownFolder::Music) => Icon::Music,
            PlaceKind::Known(KnownFolder::Videos) => Icon::Video,
            PlaceKind::Home => Icon::Home,
            PlaceKind::Drive => Icon::Drive,
        }
    }
}

const INK: Color32 = Color32::from_rgb(96, 100, 108);
const PAPER: Color32 = Color32::from_rgb(255, 255, 255);

/// Draws an icon into a square. `link` marks a junction or symbolic link;
/// `dim` greys it out.
pub(super) fn paint(painter: &Painter, rect: Rect, icon: Icon, link: bool, dim: bool) {
    let scale = rect.width() / 16.0;
    let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
    let p = |x: f32, y: f32| rect.min + vec2(x, y) * scale;
    let line = |width: f32, colour: Color32| Stroke::new(width * scale, fade(colour));
    let fill_rect = |x0: f32, y0: f32, x1: f32, y1: f32, fill: Color32, stroke: Stroke| {
        painter.rect(
            Rect::from_min_max(p(x0, y0), p(x1, y1)),
            scale,
            fade(fill),
            stroke,
            StrokeKind::Inside,
        );
    };
    let shape = |points: &[(f32, f32)], fill: Color32, stroke: Stroke| {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::convex_polygon(points, fade(fill), stroke));
    };
    let stroke = |points: &[(f32, f32)], width: f32, colour: Color32| {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::line(points, line(width, colour)));
    };
    let dot = |x: f32, y: f32, radius: f32, fill: Color32| {
        painter.circle_filled(p(x, y), radius * scale, fade(fill));
    };

    match icon {
        Icon::Folder => {
            let edge = line(0.8, Color32::from_rgb(176, 125, 20));
            let tab = Color32::from_rgb(226, 167, 45);
            shape(
                &[
                    (1.0, 3.0),
                    (6.0, 3.0),
                    (8.0, 5.0),
                    (15.0, 5.0),
                    (15.0, 13.5),
                    (1.0, 13.5),
                ],
                tab,
                edge,
            );
            fill_rect(1.0, 6.0, 15.0, 13.5, Color32::from_rgb(250, 208, 92), edge);
        }
        Icon::File | Icon::Document => {
            shape(
                &[
                    (3.0, 1.0),
                    (10.0, 1.0),
                    (13.0, 4.0),
                    (13.0, 15.0),
                    (3.0, 15.0),
                ],
                PAPER,
                line(1.0, INK),
            );
            stroke(&[(10.0, 1.0), (10.0, 4.0), (13.0, 4.0)], 1.0, INK);
            if icon == Icon::Document {
                for y in [7.0, 9.5, 12.0] {
                    stroke(&[(5.0, y), (11.0, y)], 1.0, ACCENT);
                }
            }
        }
        Icon::Drive => {
            fill_rect(
                1.0,
                5.0,
                15.0,
                12.0,
                Color32::from_rgb(196, 200, 207),
                line(1.0, INK),
            );
            stroke(&[(3.0, 8.5), (9.0, 8.5)], 1.2, INK);
            dot(12.3, 8.5, 1.1, Color32::from_rgb(46, 160, 67));
        }
        Icon::Desktop => {
            fill_rect(
                1.0,
                2.0,
                15.0,
                11.5,
                Color32::from_rgb(120, 178, 232),
                line(1.0, INK),
            );
            stroke(&[(8.0, 11.5), (8.0, 14.0)], 1.6, INK);
            stroke(&[(5.0, 14.0), (11.0, 14.0)], 1.4, INK);
        }
        Icon::Download => {
            fill_rect(6.5, 1.0, 9.5, 8.0, ACCENT, Stroke::NONE);
            shape(
                &[(3.5, 7.0), (12.5, 7.0), (8.0, 11.8)],
                ACCENT,
                Stroke::NONE,
            );
            stroke(
                &[(2.0, 11.0), (2.0, 14.0), (14.0, 14.0), (14.0, 11.0)],
                1.4,
                INK,
            );
        }
        Icon::Picture => {
            fill_rect(1.0, 2.0, 15.0, 14.0, PAPER, line(1.0, INK));
            shape(
                &[(2.5, 12.5), (6.5, 7.0), (10.5, 12.5)],
                Color32::from_rgb(74, 154, 96),
                Stroke::NONE,
            );
            shape(
                &[(8.0, 12.5), (11.0, 9.0), (13.5, 12.5)],
                Color32::from_rgb(112, 182, 122),
                Stroke::NONE,
            );
            dot(11.0, 5.5, 1.5, Color32::from_rgb(240, 176, 48));
        }
        Icon::Music => {
            let note = Color32::from_rgb(142, 84, 190);
            stroke(
                &[(6.8, 12.0), (6.8, 3.6), (13.6, 2.2), (13.6, 10.6)],
                1.4,
                note,
            );
            dot(4.8, 12.2, 2.2, note);
            dot(11.6, 10.8, 2.2, note);
        }
        Icon::Video => {
            fill_rect(
                1.0,
                3.0,
                15.0,
                13.0,
                Color32::from_rgb(80, 84, 94),
                Stroke::NONE,
            );
            shape(&[(6.2, 5.4), (11.2, 8.0), (6.2, 10.6)], PAPER, Stroke::NONE);
        }
        Icon::Home => {
            fill_rect(
                3.5,
                7.0,
                12.5,
                14.5,
                Color32::from_rgb(236, 219, 190),
                line(0.8, INK),
            );
            shape(
                &[(1.0, 8.0), (8.0, 1.5), (15.0, 8.0)],
                Color32::from_rgb(188, 84, 70),
                Stroke::NONE,
            );
            fill_rect(6.8, 10.0, 9.2, 14.5, INK, Stroke::NONE);
        }
    }

    if link {
        fill_rect(0.0, 9.0, 7.0, 16.0, PAPER, line(0.8, INK));
        stroke(&[(1.8, 14.2), (5.0, 11.0)], 1.2, ACCENT);
        stroke(&[(2.6, 10.8), (5.2, 10.8), (5.2, 13.4)], 1.2, ACCENT);
    }
}

/// Six dots that say something can be dragged.
pub(super) fn grip(ui: &Ui, centre: Pos2, strong: bool) {
    let colour = if strong {
        ACCENT
    } else {
        ui.visuals().weak_text_color().gamma_multiply(0.6)
    };
    for x in [-2.0, 2.0] {
        for y in [-4.0, 0.0, 4.0] {
            ui.painter().circle_filled(centre + vec2(x, y), 1.0, colour);
        }
    }
}

/// Marks what was typed by hand.
pub(super) fn pencil(ui: &mut Ui, label: &str) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
    let shape = |points: &[(f32, f32)]| {
        let points = points.iter().map(|&(x, y)| rect.min + vec2(x, y)).collect();
        let shape = Shape::convex_polygon(points, ACCENT, Stroke::NONE);
        ui.painter().add(shape);
    };
    shape(&[(3.1, 7.6), (9.4, 1.3), (11.9, 3.8), (5.6, 10.1)]);
    shape(&[(2.4, 8.4), (4.8, 10.8), (1.2, 12.0)]);
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, label));
    response.on_hover_text(label);
}

/// Names a button that shows only a symbol, for screen readers and automation.
pub(super) fn name(button: &Response, enabled: bool, label: &str) {
    button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
}

/// A square button with a drawn arrow, for the path bar.
fn arrow_button(
    ui: &mut Ui,
    enabled: bool,
    label: &str,
    draw: impl FnOnce(&Painter, Rect, Color32),
) -> Response {
    let size = vec2(26.0, ui.spacing().interact_size.y);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let visuals = ui.style().interact(&response);
            ui.painter().rect(
                rect,
                visuals.corner_radius,
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                StrokeKind::Inside,
            );
            let inner = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
            draw(ui.painter(), inner, visuals.fg_stroke.color);
            response
        })
        .inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response.on_hover_text(label)
}

pub(super) fn up_button(ui: &mut Ui, enabled: bool, label: &str) -> Response {
    arrow_button(ui, enabled, label, |painter, rect, colour| {
        let line = Stroke::new(1.6, colour);
        let tip = pos2(rect.center().x, rect.top() + 1.0);
        painter.line_segment([tip, pos2(tip.x, rect.bottom() - 1.0)], line);
        painter.add(Shape::line(
            vec![tip + vec2(-4.5, 4.5), tip, tip + vec2(4.5, 4.5)],
            line,
        ));
    })
}

pub(super) fn refresh_button(ui: &mut Ui, enabled: bool, label: &str) -> Response {
    arrow_button(ui, enabled, label, |painter, rect, colour| {
        let (centre, radius) = (rect.center(), 5.2);
        let at = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            centre + vec2(cos, sin) * radius
        };
        // Clockwise from a little past the top, ending at the right.
        let arc: Vec<Pos2> = (0..=24)
            .map(|i| at(-40.0 + 300.0 * (i as f32 / 24.0)))
            .collect();
        painter.add(Shape::line(arc, Stroke::new(1.5, colour)));
        let tip = at(-40.0);
        painter.add(Shape::convex_polygon(
            vec![
                tip + vec2(2.8, 2.4),
                tip + vec2(-2.6, 1.8),
                tip + vec2(1.4, -3.0),
            ],
            colour,
            Stroke::NONE,
        ));
    })
}

/// Expand and collapse triangle of the folder tree.
pub(super) fn triangle(painter: &Painter, rect: Rect, open: bool, colour: Color32) {
    let c = rect.center();
    let points = if open {
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(4.0, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -4.0),
            c + vec2(3.0, 0.0),
            c + vec2(-2.0, 4.0),
        ]
    };
    painter.add(Shape::convex_polygon(points, colour, Stroke::NONE));
}
