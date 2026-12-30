//! Compact spacing and colours: a light Windows tool by default, dark on request.

use std::ops::Range;

use egui::accesskit::Role;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, CornerRadius, FontSelection, Frame, Response, Stroke, Ui, Visuals, vec2};
use rn_config::Theme;
use rn_core::changed_spans;

/// The blue of the program icon.
pub(crate) const ACCENT: Color32 = Color32::from_rgb(37, 99, 190);

pub(crate) fn install(ctx: &egui::Context, theme: Theme) {
    ctx.all_styles_mut(|style| {
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(6.0, 4.0);
        spacing.button_padding = vec2(6.0, 2.0);
        spacing.interact_size = vec2(32.0, 20.0);
        spacing.icon_width = 14.0;
        spacing.icon_width_inner = 8.0;
        spacing.indent = 14.0;
        if let Some(heading) = style.text_styles.get_mut(&egui::TextStyle::Heading) {
            heading.size = 15.0;
        }
        style.animation_time = 0.05;
    });
    ctx.set_visuals_of(egui::Theme::Light, light());
    ctx.set_visuals_of(egui::Theme::Dark, dark());
    apply(ctx, theme);
}

pub(crate) fn apply(ctx: &egui::Context, theme: Theme) {
    ctx.set_theme(match theme {
        Theme::Dark => egui::ThemePreference::Dark,
        Theme::Light => egui::ThemePreference::Light,
        Theme::System => egui::ThemePreference::System,
    });
}

fn shape(visuals: &mut Visuals) {
    let radius = CornerRadius::same(4);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
}

fn light() -> Visuals {
    let mut v = Visuals::light();
    shape(&mut v);
    let line = |colour| Stroke::new(1.0, colour);

    v.panel_fill = Color32::from_gray(241);
    v.window_fill = Color32::from_gray(250);
    v.extreme_bg_color = Color32::WHITE;
    v.faint_bg_color = Color32::from_rgb(247, 249, 252);
    v.selection.bg_fill = Color32::from_rgb(204, 228, 247);
    v.selection.stroke = line(Color32::from_rgb(16, 62, 128));
    v.hyperlink_color = ACCENT;
    v.error_fg_color = Color32::from_rgb(176, 32, 24);
    v.warn_fg_color = Color32::from_rgb(138, 84, 0);

    v.widgets.noninteractive.bg_stroke = line(Color32::from_gray(206));
    v.widgets.noninteractive.fg_stroke = line(Color32::from_gray(32));
    v.weak_text_color = Some(Color32::from_gray(104));

    v.widgets.inactive.weak_bg_fill = Color32::from_gray(253);
    v.widgets.inactive.bg_fill = Color32::WHITE;
    v.widgets.inactive.bg_stroke = line(Color32::from_gray(186));
    v.widgets.inactive.fg_stroke = line(Color32::from_gray(24));

    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(229, 241, 251);
    v.widgets.hovered.bg_fill = Color32::from_rgb(229, 241, 251);
    v.widgets.hovered.bg_stroke = line(ACCENT);

    v.widgets.active.weak_bg_fill = Color32::from_rgb(204, 228, 247);
    v.widgets.active.bg_fill = Color32::from_rgb(204, 228, 247);
    v.widgets.active.bg_stroke = line(Color32::from_rgb(16, 62, 128));

    v.widgets.open.weak_bg_fill = Color32::from_rgb(229, 241, 251);
    v.widgets.open.bg_stroke = line(ACCENT);
    v
}

fn dark() -> Visuals {
    let mut v = Visuals::dark();
    shape(&mut v);
    v.hyperlink_color = Color32::from_rgb(122, 176, 255);
    v.selection.bg_fill = Color32::from_rgb(28, 74, 138);
    v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(214);
    v.widgets.noninteractive.bg_stroke.color = Color32::from_gray(72);
    v.widgets.inactive.fg_stroke.color = Color32::from_gray(214);
    v.weak_text_color = Some(Color32::from_gray(156));
    v
}

/// Row backgrounds that mark conflicts and warnings in the list.
pub(crate) fn problem_fill(visuals: &Visuals, error: bool) -> Color32 {
    match (visuals.dark_mode, error) {
        (false, true) => Color32::from_rgb(253, 222, 219),
        (false, false) => Color32::from_rgb(255, 242, 204),
        (true, true) => Color32::from_rgb(88, 36, 34),
        (true, false) => Color32::from_rgb(78, 62, 20),
    }
}

/// The box around one group of settings. An active one stands out.
pub(crate) fn card(ui: &Ui, active: bool) -> Frame {
    let visuals = ui.visuals();
    let line = if active {
        Stroke::new(1.0, ACCENT)
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    Frame::new()
        .fill(if visuals.dark_mode {
            visuals.faint_bg_color
        } else {
            Color32::WHITE
        })
        .stroke(line)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
}

/// A side panel's scrolling content, clear of its scroll bar.
pub(crate) fn panel_scroll(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.spacing_mut().scroll.floating_allocated_width = 9.0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, content);
}

/// The list lies on white, as in the file manager.
pub(crate) fn list_frame(ui: &Ui) -> Frame {
    let visuals = ui.visuals();
    Frame::central_panel(ui.style()).fill(if visuals.dark_mode {
        visuals.panel_fill
    } else {
        visuals.extreme_bg_color
    })
}

/// A button that is either on or off.
pub(crate) fn chip(ui: &mut Ui, active: bool, label: &str) -> Response {
    let mut button = egui::Button::new(label).selected(active);
    if active {
        button = button.stroke(Stroke::new(1.0, ACCENT));
    }
    let response = ui.add(button);
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(Role::Button, enabled, active, label));
    response
}

/// Menus draw no outlines, which would leave a choice that is off invisible.
pub(crate) fn menu_choice(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.scope(|ui| {
        let line = ui.visuals().widgets.noninteractive.fg_stroke.color;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, line.gamma_multiply(0.5));
        add(ui)
    })
    .inner
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    Removed,
    Added,
}

/// Text in the given colour with some of its bytes marked as changed.
pub(crate) fn marked(
    ui: &Ui,
    text: &str,
    colour: Color32,
    spans: &[Range<usize>],
    mark: Mark,
) -> LayoutJob {
    let plain = TextFormat::simple(FontSelection::Default.resolve(ui.style()), colour);
    let dark = ui.visuals().dark_mode;
    let mut changed = plain.clone();
    changed.background = match (mark, dark) {
        (Mark::Removed, false) => Color32::from_rgb(252, 214, 210),
        (Mark::Removed, true) => Color32::from_rgb(104, 44, 42),
        (Mark::Added, false) => Color32::from_rgb(205, 236, 208),
        (Mark::Added, true) => Color32::from_rgb(34, 84, 48),
    };
    changed.expand_bg = 0.0;
    if mark == Mark::Removed {
        changed.strikethrough = Stroke::new(1.0, colour.gamma_multiply(0.7));
    }
    let mut job = LayoutJob::default();
    let mut at = 0;
    for span in spans {
        job.append(&text[at..span.start], 0.0, plain.clone());
        job.append(&text[span.clone()], 0.0, changed.clone());
        at = span.end;
    }
    job.append(&text[at..], 0.0, plain);
    job.wrap = TextWrapping {
        max_rows: 1,
        break_anywhere: true,
        ..TextWrapping::default()
    };
    job
}

/// `old  →  new` on one line, with the differences marked.
pub(crate) fn before_after(ui: &Ui, old: &str, new: &str) -> LayoutJob {
    let (removed, added) = changed_spans(old, new);
    let colour = ui.visuals().text_color();
    let mut job = marked(ui, old, colour, &removed, Mark::Removed);
    let arrow = TextFormat::simple(
        FontSelection::Default.resolve(ui.style()),
        ui.visuals().weak_text_color(),
    );
    job.append("  →  ", 0.0, arrow);
    let new = marked(ui, new, colour, &added, Mark::Added);
    for section in &new.sections {
        let text = &new.text[section.byte_range.start.0..section.byte_range.end.0];
        job.append(text, 0.0, section.format.clone());
    }
    job
}
