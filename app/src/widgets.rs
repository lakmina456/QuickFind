//! Small drawn controls shared by the window: pill buttons, icon buttons, links.

use crate::theme::Pal;
use eframe::egui::{
    self, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType,
};

pub struct Look {
    pub fill: Color32,
    pub fill_hover: Color32,
    pub stroke: Stroke,
    pub text: Color32,
    pub text_hover: Color32,
    pub font: FontId,
    pub radius: u8,
    pub height: f32,
    pub pad_x: f32,
    pub min_w: f32,
}

/// Gives a drawn control a role and name for screen readers (Narrator, NVDA, VoiceOver) and draws
/// a 2 px accent ring around it while it has keyboard focus. `selected` marks a toggle's state.
pub fn accessible(
    ui: &Ui,
    resp: &Response,
    rect: Rect,
    radius: impl Into<CornerRadius>,
    typ: WidgetType,
    label: &str,
    selected: Option<bool>,
) {
    let enabled = ui.is_enabled();
    resp.widget_info(|| match selected {
        Some(on) => WidgetInfo::selected(typ, enabled, on, label),
        None => WidgetInfo::labeled(typ, enabled, label),
    });
    focus_ring(ui, resp, rect, radius);
}

/// The keyboard focus ring (WCAG 2.4.7): 2 px in the accent colour, just outside the control.
pub fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: impl Into<CornerRadius>) {
    if resp.has_focus() {
        let accent = crate::theme::get(ui.ctx()).accent;
        ui.painter().rect_stroke(rect.expand(1.0), radius, Stroke::new(2.0_f32, accent), StrokeKind::Outside);
    }
}

/// A rounded button that draws itself (no egui button chrome).
pub fn button(ui: &mut Ui, label: &str, look: &Look) -> Response {
    toggle_button(ui, label, look, None)
}

/// Like `button`, and screen readers hear whether it is on.
pub fn toggle_button(ui: &mut Ui, label: &str, look: &Look, on: Option<bool>) -> Response {
    drawn(ui, label, label, look, on)
}

/// The drawn button; `name` is what screen readers say when the label is a symbol (".*", "Aa").
fn drawn(ui: &mut Ui, label: &str, name: &str, look: &Look, on: Option<bool>) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), look.font.clone(), look.text);
    let w = (galley.size().x + look.pad_x * 2.0).max(look.min_w);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, look.height), Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered { look.fill_hover } else { look.fill };
    let color = if hovered { look.text_hover } else { look.text };
    let r = CornerRadius::same(look.radius);
    ui.painter().rect_filled(rect, r, fill);
    if look.stroke.width > 0.0 {
        ui.painter().rect_stroke(rect, r, look.stroke, StrokeKind::Inside);
    }
    let galley = ui.painter().layout_no_wrap(label.to_string(), look.font.clone(), color);
    let pos = rect.center() - galley.size() / 2.0;
    ui.painter().galley(pos, galley, color);
    accessible(ui, &resp, rect, r, if on.is_some() { WidgetType::SelectableLabel } else { WidgetType::Button }, name, on);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Segment inside a segmented control (file-type pills): accent fill when selected.
pub fn segment(ui: &mut Ui, pal: &Pal, label: &str, on: bool, min_w: f32) -> Response {
    let look = Look {
        fill: if on { pal.accent_fill } else { Color32::TRANSPARENT },
        fill_hover: if on { pal.accent_fill } else { pal.hover },
        stroke: Stroke::NONE,
        text: if on { pal.on_accent } else { pal.dim },
        text_hover: if on { pal.on_accent } else { pal.text },
        font: if on { crate::theme::semibold(13.0) } else { crate::theme::medium(13.0) },
        radius: 9,
        height: 34.0,
        pad_x: 14.0,
        min_w,
    };
    toggle_button(ui, label, &look, Some(on))
}

/// Option toggle inside the search card (Aa, Word, Path, é, .*); `name` is the spoken name.
pub fn option(ui: &mut Ui, pal: &Pal, label: &str, name: &str, on: bool) -> Response {
    let look = Look {
        fill: if on { pal.accent_fill } else { Color32::TRANSPARENT },
        fill_hover: if on { pal.accent_fill } else { pal.hover },
        stroke: Stroke::NONE,
        text: if on { pal.on_accent } else { pal.dim },
        text_hover: if on { pal.on_accent } else { pal.text },
        font: crate::theme::semibold(13.0),
        radius: 8,
        height: 32.0,
        pad_x: 10.0,
        min_w: 42.0,
    };
    drawn(ui, label, name, &look, Some(on))
}

/// Secondary action button (panel2 fill, outlined, radius 10).
pub fn action(ui: &mut Ui, pal: &Pal, label: &str, width: Option<f32>) -> Response {
    let look = Look {
        fill: pal.panel2,
        fill_hover: pal.hover,
        stroke: Stroke::new(1.0_f32, pal.line),
        text: pal.text,
        text_hover: pal.text,
        font: crate::theme::medium(13.0),
        radius: 10,
        height: 38.0,
        pad_x: 16.0,
        min_w: width.unwrap_or(0.0),
    };
    button(ui, label, &look)
}

/// Filled accent action button.
pub fn primary(ui: &mut Ui, pal: &Pal, label: &str, width: Option<f32>) -> Response {
    let look = Look {
        fill: pal.accent_fill,
        fill_hover: pal.accent_fill.gamma_multiply(0.92),
        stroke: Stroke::NONE,
        text: pal.on_accent,
        text_hover: pal.on_accent,
        font: crate::theme::semibold(13.0),
        radius: 10,
        height: 38.0,
        pad_x: 16.0,
        min_w: width.unwrap_or(0.0),
    };
    button(ui, label, &look)
}

/// A square icon button (Segoe MDL2 glyph).
pub fn icon_button(ui: &mut Ui, pal: &Pal, glyph: &str, size: Vec2, hover_fill: Color32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 8.0, hover_fill);
    }
    let color = if hovered { pal.text } else { pal.dim };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, crate::theme::icons(14.0), color);
    accessible(ui, &resp, rect, 8.0, WidgetType::Button, tip, None);
    resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
}

/// A small `egui::Frame` look used for cards.
pub fn card(pal: &Pal, radius: u8) -> egui::Frame {
    egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0_f32, pal.line)).corner_radius(radius)
}

/// A pill with a chevron that opens a short list (the Size and Modified filters).
pub fn dropdown(ui: &mut Ui, pal: &Pal, label: &str, on: bool) -> Response {
    let font = if on { crate::theme::semibold(13.0) } else { crate::theme::medium(13.0) };
    let text = if on { pal.accent_ink } else { pal.text };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text);
    let w = galley.size().x + 13.0 + 8.0 + 10.0 + 12.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let fill = if on {
        pal.accent_soft
    } else if resp.hovered() {
        pal.hover
    } else {
        pal.panel
    };
    let r = CornerRadius::same(15);
    ui.painter().rect_filled(rect, r, fill);
    ui.painter().rect_stroke(rect, r, Stroke::new(1.0_f32, if on { pal.accent } else { pal.line }), StrokeKind::Inside);
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + 13.0, y), galley, text);
    let chevron = egui::pos2(rect.right() - 17.0, rect.center().y);
    ui.painter().text(
        chevron,
        egui::Align2::CENTER_CENTER,
        "\u{E70D}",
        crate::theme::icons(9.0),
        if on { pal.accent_ink } else { pal.dim },
    );
    accessible(ui, &resp, rect, r, WidgetType::ComboBox, label, None);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// An active filter shown inside the search box; a click takes it off.
pub fn removable(ui: &mut Ui, pal: &Pal, label: &str) -> Response {
    let font = crate::theme::semibold(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, pal.accent_ink);
    let w = galley.size().x + 10.0 + 6.0 + 10.0 + 9.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let r = CornerRadius::same(13);
    let fill = if resp.hovered() { pal.accent_soft.gamma_multiply(1.4) } else { pal.accent_soft };
    ui.painter().rect_filled(rect, r, fill);
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + 10.0, y), galley, pal.accent_ink);
    let x = egui::pos2(rect.right() - 14.0, rect.center().y);
    ui.painter().text(x, egui::Align2::CENTER_CENTER, "\u{E711}", crate::theme::icons(8.0), pal.accent_ink);
    let name = format!("Remove filter: {label}");
    accessible(ui, &resp, rect, r, WidgetType::Button, &name, None);
    resp.on_hover_text(name).on_hover_cursor(CursorIcon::PointingHand)
}
