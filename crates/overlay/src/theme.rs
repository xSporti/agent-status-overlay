//! All colors, sizes and shared controls. The rules behind them are in STYLE.md.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Response, Shape, text::LayoutJob,
    RichText, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use std::sync::Arc;

/// Window tint. `GLASS` lies over the blurred desktop, `SOLID` is used without blur.
pub const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(0x1c, 0x1c, 0x1e, 0xdc);
pub const SOLID: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1e);
/// Surfaces are white or black veils, so they work on glass and on the solid window.
pub const CARD: Color32 = veil(0x12);
pub const EDGE: Color32 = veil(0x16);
pub const FILL: Color32 = veil(0x1c);
pub const FILL_HOVER: Color32 = veil(0x24);
pub const FILL_PRESSED: Color32 = veil(0x12);
pub const INSET: Color32 = Color32::from_black_alpha(0x48);

pub const TEXT: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf7);
pub const MUTED: Color32 = Color32::from_rgb(0xbe, 0xbe, 0xc4);
/// Secondary text on `FILL`, where `MUTED` is too dark.
pub const MUTED_ON_FILL: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe9);

/// Fill of the main action. Darker than the iOS blue, so white text stays readable.
pub const ACCENT: Color32 = Color32::from_rgb(0x0a, 0x6c, 0xe0);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x0a, 0x62, 0xcc);
pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(0x09, 0x55, 0xb0);
/// Blue for text and thin lines.
pub const LINK: Color32 = Color32::from_rgb(0x84, 0xc1, 0xff);

pub const WAITING: Color32 = Color32::from_rgb(0xff, 0xb3, 0x40);
pub const WORKING: Color32 = Color32::from_rgb(0x40, 0x9c, 0xff);
pub const FINISHED: Color32 = Color32::from_rgb(0x30, 0xd1, 0x58);

pub const CRITICAL: Color32 = Color32::from_rgb(0xff, 0xad, 0xa6);
/// Fill of bars at the critical level.
pub const CRITICAL_FILL: Color32 = Color32::from_rgb(0xff, 0x45, 0x3a);
/// Tint and edge of a card that needs the user.
pub const ALERT: Color32 = Color32::from_rgba_unmultiplied_const(0xff, 0x9f, 0x0a, 0x26);
pub const ALERT_EDGE: Color32 = Color32::from_rgba_unmultiplied_const(0xff, 0xb3, 0x40, 0xa0);
/// Percent from which a limit warns. The same steps as in Claude's own usage display.
pub const LEVEL_WARNING: f32 = 75.0;
pub const LEVEL_CRITICAL: f32 = 90.0;

pub const RADIUS_CARD: u8 = 16;
pub const RADIUS_CONTROL: u8 = 10;
pub const WINDOW_MARGIN: i8 = 10;
pub const CARD_MARGIN: i8 = 14;
pub const CARD_GAP: f32 = 8.0;
pub const SECTION_GAP: f32 = 6.0;
pub const CONTROL_HEIGHT: f32 = 34.0;
pub const ICON_SIZE: f32 = 24.0;
pub const GAUGE_SIZE: f32 = 30.0;
/// State marks, and the column of the history they stand in.
pub const MARK_SIZE: f32 = 8.0;

pub const SIZE_BODY: f32 = 13.0;
pub const SIZE_SMALL: f32 = 11.5;
pub const SIZE_GAUGE: f32 = 10.5;

const SEMIBOLD: &str = "semibold";

const fn veil(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, alpha)
}

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::from_rgb(0x2c, 0x2c, 0x2e);
        visuals.window_stroke = Stroke::new(1.0, EDGE);
        visuals.extreme_bg_color = INSET;
        visuals.override_text_color = Some(TEXT);
        visuals.weak_text_color = Some(MUTED);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, LINK);
        visuals.indent_has_left_vline = false;
        let widgets = &mut visuals.widgets;
        for (widget, fill) in [
            (&mut widgets.inactive, FILL),
            (&mut widgets.hovered, FILL_HOVER),
            (&mut widgets.active, FILL_PRESSED),
            (&mut widgets.open, FILL),
        ] {
            widget.corner_radius = CornerRadius::same(RADIUS_CONTROL);
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.expansion = 0.0;
        }
        // Buttons draw this stroke when they have the keyboard focus.
        widgets.active.bg_stroke = Stroke::new(1.0, EDGE);
        style.text_styles.insert(TextStyle::Body, FontId::proportional(SIZE_BODY));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(SIZE_BODY));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(SIZE_SMALL));
        // Details are behind the pointer, so they come quickly.
        style.interaction.tooltip_delay = 0.2;
        style.spacing.item_spacing = vec2(8.0, 4.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
    });
}

/// Segoe UI if present. The bundled fonts stay as fallback for missing glyphs.
pub fn fonts(ctx: &egui::Context) {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, file) in [(FontFamily::Proportional, "segoeui.ttf"), (FontFamily::Name(SEMIBOLD.into()), "seguisb.ttf")] {
        let mut names = fallback.clone();
        if let Ok(bytes) = std::fs::read(format!(r"{windows}\Fonts\{file}")) {
            fonts.font_data.insert(file.into(), Arc::new(FontData::from_owned(bytes)));
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);
}

/// Semibold text. Uses the regular font if `fonts` was not called, as in tests.
pub fn strong(ui: &Ui, text: impl Into<String>, size: f32) -> RichText {
    let family = FontFamily::Name(SEMIBOLD.into());
    let known = ui.ctx().fonts(|fonts| fonts.definitions().families.contains_key(&family));
    RichText::new(text).font(FontId::new(size, if known { family } else { FontFamily::Proportional }))
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(SIZE_SMALL).color(MUTED)
}

/// Wrapped text, cut off with "…" after `rows` lines.
pub fn lines(ui: &mut Ui, text: &str, size: f32, color: Color32, rows: usize) -> Response {
    let mut job = LayoutJob::simple(text.to_owned(), FontId::proportional(size), color, ui.available_width());
    job.wrap.max_rows = rows;
    let galley = ui.painter().layout_job(job);
    ui.add(egui::Label::new(galley).selectable(false))
}

/// Makes everything `content` draws one clickable row.
pub fn row(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) -> Response {
    let background = ui.painter().add(Shape::Noop);
    let inner = ui.scope(|ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    let response = ui.interact(inner.response.rect, ui.scope_id().with("row"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if response.hovered() {
        let shape = Shape::rect_filled(response.rect.expand2(vec2(8.0, 4.0)), CornerRadius::same(RADIUS_CONTROL), CARD);
        ui.painter().set(background, shape);
    }
    focus_ring(ui, &response, RADIUS_CONTROL);
    response
}

/// Text color and bar color for a limit used to this percentage.
pub fn level(percent: f32) -> (Color32, Color32) {
    match percent {
        p if p >= LEVEL_CRITICAL => (CRITICAL, CRITICAL_FILL),
        p if p >= LEVEL_WARNING => (WAITING, WAITING),
        _ => (MUTED, WORKING),
    }
}

/// A ring filled to `percent` with the number in it.
pub fn gauge(ui: &mut Ui, percent: f32, name: &str) -> Response {
    const LINE: f32 = 3.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(GAUGE_SIZE), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    let radius = (GAUGE_SIZE - LINE) / 2.0;
    let painter = ui.painter();
    painter.circle_stroke(rect.center(), radius, Stroke::new(LINE, FILL_HOVER));
    let (text_color, color) = level(percent);
    let share = percent.clamp(0.0, 100.0) / 100.0;
    if share > 0.0 {
        let steps = (share * 48.0).ceil();
        let point = |step: f32| rect.center() + radius * Vec2::angled((step / steps * share - 0.25) * std::f32::consts::TAU);
        painter.line((0..=steps as u32).map(|step| point(step as f32)).collect(), Stroke::new(LINE, color));
    }
    let number = strong(ui, format!("{percent:.0}"), SIZE_GAUGE).color(if text_color == MUTED { TEXT } else { text_color });
    ui.put(rect, egui::Label::new(number).selectable(false));
    response
}

/// `alert` marks a card that needs the user.
pub fn card(ui: &mut Ui, alert: bool, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(if alert { ALERT } else { CARD })
        .stroke(Stroke::new(1.0, if alert { ALERT_EDGE } else { EDGE }))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// The mark of a state: a dot, or a ring for what is still going on.
pub fn mark(ui: &mut Ui, color: Color32, filled: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(MARK_SIZE), Sense::hover());
    paint_mark(ui, rect.center(), color, filled);
}

fn paint_mark(ui: &Ui, center: egui::Pos2, color: Color32, filled: bool) {
    if filled {
        ui.painter().circle_filled(center, 3.5, color);
    } else {
        ui.painter().circle_stroke(center, 3.0, Stroke::new(1.5, color));
    }
}

/// Shows that a row opens. The row itself takes the click.
pub fn chevron(ui: &mut Ui, open: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(MARK_SIZE), Sense::hover());
    let y = if open { -1.5 } else { 1.5 };
    let points = [(-3.0, -y), (0.0, y), (3.0, -y)].map(|(x, y)| rect.center() + vec2(x, y));
    ui.painter().line(points.to_vec(), Stroke::new(1.3, MUTED));
}

/// One entry of a history.
pub struct Node {
    pub text: String,
    pub time: String,
    pub rows: usize,
    pub color: Color32,
    pub text_color: Color32,
    pub hollow: bool,
    /// Words of Claude, not a tool call.
    pub said: bool,
}

impl Default for Node {
    fn default() -> Self {
        Self { text: String::new(), time: String::new(), rows: 1, color: MUTED, text_color: TEXT, hollow: false, said: false }
    }
}

/// Entries on a line, like the graph of a git log.
pub fn timeline(ui: &mut Ui, nodes: &[Node]) {
    const TIME_WIDTH: f32 = 44.0;
    const GAP: f32 = 5.0;
    let mut previous: Option<egui::Pos2> = None;
    for (index, node) in nodes.iter().enumerate() {
        let indent = MARK_SIZE + ui.spacing().item_spacing.x;
        let width = ui.available_width();
        let mut job = LayoutJob::simple(node.text.clone(), FontId::proportional(SIZE_SMALL), node.text_color, width - indent - TIME_WIDTH);
        job.wrap.max_rows = node.rows;
        let galley = ui.painter().layout_job(job);
        let row_height = galley.rows.first().map_or(SIZE_SMALL, |row| row.height());
        let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y + GAP), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &node.text));
        let center = pos2(rect.left() + MARK_SIZE / 2.0, rect.top() + row_height / 2.0);
        if let Some(previous) = previous {
            let ends = [previous + vec2(0.0, 6.0), center - vec2(0.0, 6.0)];
            ui.painter().line_segment(ends, Stroke::new(1.0, FILL_HOVER));
        }
        previous = Some(center);
        paint_mark(ui, center, node.color, !node.hollow);
        ui.painter().galley(pos2(rect.left() + indent, rect.top()), galley, node.text_color);
        // Steps of the same minute share one time.
        if index == 0 || nodes[index - 1].time != node.time {
            let time = ui.painter().layout_no_wrap(node.time.clone(), FontId::proportional(SIZE_SMALL), MUTED);
            ui.painter().galley(pos2(rect.right() - time.size().x, rect.top()), time, MUTED);
        }
    }
}

/// A filled button of the given width. `main` marks the one main action of a request.
pub fn button(ui: &mut Ui, text: &str, width: f32, enabled: bool, main: bool) -> Response {
    let text = strong(ui, text, SIZE_BODY);
    ui.scope(|ui| {
        if main {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = ACCENT;
            widgets.hovered.weak_bg_fill = ACCENT_HOVER;
            widgets.active.weak_bg_fill = ACCENT_PRESSED;
        }
        let button = egui::Button::new(text.color(if main { Color32::WHITE } else { TEXT }));
        ui.add_enabled(enabled, button.min_size(vec2(width, CONTROL_HEIGHT)))
    })
    .inner
}

pub fn field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let response = ui.add(
        TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(MUTED))
            .margin(Margin::symmetric(12, 8))
            .desired_width(f32::INFINITY),
    );
    focus_ring(ui, &response, RADIUS_CONTROL);
    response
}

#[derive(Clone, Copy)]
pub enum Icon {
    Close,
    Up,
    Down,
    Left,
    Right,
    Sound,
    Muted,
}

/// A round button with a drawn sign, without a surface until the pointer is on it. `name` is what screen readers and tests see.
pub fn icon(ui: &mut Ui, icon: Icon, name: &str, hint: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let painter = ui.painter();
    let center = rect.center();
    if response.hovered() {
        painter.circle_filled(center, ICON_SIZE / 2.0, fill(&response));
    }
    let stroke = Stroke::new(1.5, if response.hovered() { TEXT } else { MUTED });
    let line = |points: &[(f32, f32)]| {
        painter.line(points.iter().map(|(x, y)| center + vec2(*x, *y)).collect(), stroke);
    };
    match icon {
        Icon::Close => {
            line(&[(-3.5, -3.5), (3.5, 3.5)]);
            line(&[(3.5, -3.5), (-3.5, 3.5)]);
        }
        Icon::Up => line(&[(-4.0, 2.0), (0.0, -2.0), (4.0, 2.0)]),
        Icon::Down => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        Icon::Left => line(&[(2.0, -4.0), (-2.0, 0.0), (2.0, 4.0)]),
        Icon::Right => line(&[(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)]),
        Icon::Sound | Icon::Muted => {
            line(&[(-5.5, -1.8), (-3.2, -1.8), (-0.3, -4.5), (-0.3, 4.5), (-3.2, 1.8), (-5.5, 1.8), (-5.5, -1.8)]);
            if matches!(icon, Icon::Sound) {
                line(&[(2.4, -2.2), (3.3, 0.0), (2.4, 2.2)]);
                line(&[(4.6, -4.0), (6.0, 0.0), (4.6, 4.0)]);
            } else {
                line(&[(2.4, -2.0), (6.4, 2.0)]);
                line(&[(6.4, -2.0), (2.4, 2.0)]);
            }
        }
    }
    focus_ring(ui, &response, (ICON_SIZE / 2.0) as u8);
    response.on_hover_text(hint)
}

/// One row of a choice list: label, description, and a check mark if selected.
pub fn choice(ui: &mut Ui, label: &str, description: &str, selected: bool, multi: bool) -> Response {
    let padding = vec2(12.0, 8.0);
    let mark = 24.0;
    let width = ui.available_width();
    let wrap = width - 2.0 * padding.x - mark;
    let (title, detail) = {
        let painter = ui.painter();
        let title = painter.layout(label.to_owned(), FontId::proportional(SIZE_BODY), TEXT, wrap);
        let detail = (!description.is_empty())
            .then(|| painter.layout(description.to_owned(), FontId::proportional(SIZE_SMALL), MUTED_ON_FILL, wrap));
        (title, detail)
    };
    let text_height = title.size().y + detail.as_ref().map_or(0.0, |detail| detail.size().y + 1.0);
    let height = (text_height + 2.0 * padding.y).max(CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let role = if multi { Role::CheckBox } else { Role::RadioButton };
    response.widget_info(|| WidgetInfo::selected(role, true, selected, label));
    if !description.is_empty() {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(description));
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), fill(&response));
    let mut at = pos2(rect.left() + padding.x, rect.center().y - text_height / 2.0);
    let title_height = title.size().y;
    painter.galley(at, title, TEXT);
    at.y += title_height + 1.0;
    if let Some(detail) = detail {
        painter.galley(at, detail, MUTED_ON_FILL);
    }
    let center = pos2(rect.right() - padding.x - 7.0, rect.center().y);
    if selected {
        painter.circle_filled(center, 8.5, ACCENT);
        let points = [(-3.5, 0.2), (-1.0, 2.8), (3.8, -2.6)].map(|(x, y)| center + vec2(x, y));
        painter.line(points.to_vec(), Stroke::new(1.7, Color32::WHITE));
    } else {
        painter.circle_stroke(center, 8.0, Stroke::new(1.0, MUTED));
    }
    focus_ring(ui, &response, RADIUS_CONTROL);
    response
}

/// How many sessions are in a state. Its name is in the tooltip.
pub fn count(ui: &mut Ui, count: usize, name: &str, color: Color32, filled: bool) {
    let inner = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        mark(ui, color, filled);
        ui.add(egui::Label::new(RichText::new(count.to_string()).size(SIZE_BODY)).selectable(false));
    });
    let response = ui.interact(inner.response.rect, ui.scope_id().with(name), Sense::hover());
    let text = format!("{count} {name}");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    response.on_hover_text(text);
}

fn fill(response: &Response) -> Color32 {
    if response.is_pointer_button_down_on() {
        FILL_PRESSED
    } else if response.hovered() {
        FILL_HOVER
    } else {
        FILL
    }
}

fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if response.has_focus() {
        let stroke = Stroke::new(1.5, LINK);
        ui.painter().rect_stroke(response.rect, CornerRadius::same(radius), stroke, StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f32 {
        let linear = |value: u8| {
            let value = f32::from(value) / 255.0;
            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    /// The brightest desktop is the worst case, because all text is light.
    #[test]
    fn text_is_readable_over_a_white_desktop() {
        let window = Color32::WHITE.blend(GLASS);
        let card = window.blend(CARD);
        let alert = window.blend(ALERT);
        for (name, text, background) in [
            ("muted on window", MUTED, window),
            ("waiting on window", WAITING, window),
            ("text on card", TEXT, card),
            ("muted on card", MUTED, card),
            ("link on card", LINK, card),
            ("waiting on card", WAITING, card),
            ("critical on window", CRITICAL, window),
            ("critical on card", CRITICAL, card),
            ("text on alert", TEXT, alert),
            ("muted on alert", MUTED, alert),
            ("link on alert", LINK, alert),
            ("waiting on alert", WAITING, alert),
            ("critical on alert", CRITICAL, alert),
            ("hint in field", MUTED, card.blend(INSET)),
            ("text on hovered fill", TEXT, card.blend(FILL_HOVER)),
            ("muted on hovered fill", MUTED_ON_FILL, card.blend(FILL_HOVER)),
            ("main button", Color32::WHITE, ACCENT),
        ] {
            let contrast = (luminance(text) + 0.05) / (luminance(background) + 0.05);
            assert!(contrast >= 4.5, "{name}: {contrast:.2}");
        }
    }
}
