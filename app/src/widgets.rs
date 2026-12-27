//! Small drawn controls shared by the window: buttons, tabs, icon buttons, dropdowns.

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

/// One choice in a row of text tabs (file types, search tabs). The chosen one gets a quiet neutral
/// fill, so the accent colour stays free for selection and focus.
pub fn tab(ui: &mut Ui, pal: &Pal, label: &str, on: bool) -> Response {
    let look = Look {
        fill: if on { pal.line2 } else { Color32::TRANSPARENT },
        fill_hover: if on { pal.line2 } else { pal.hover },
        stroke: Stroke::NONE,
        text: if on { pal.text } else { pal.dim },
        text_hover: pal.text,
        font: if on { crate::theme::semibold(13.0) } else { crate::theme::regular(13.0) },
        radius: 6,
        height: 28.0,
        pad_x: 9.0,
        min_w: 0.0,
    };
    toggle_button(ui, label, &look, Some(on))
}

/// Option toggle inside the search box (Aa, Word, Path, é, .*); `name` is the spoken name.
pub fn option(ui: &mut Ui, pal: &Pal, label: &str, name: &str, on: bool) -> Response {
    let look = Look {
        fill: if on { pal.accent_soft } else { Color32::TRANSPARENT },
        fill_hover: if on { pal.accent_soft } else { pal.hover },
        stroke: Stroke::NONE,
        text: if on { pal.accent_ink } else { pal.dim },
        text_hover: if on { pal.accent_ink } else { pal.text },
        font: if on { crate::theme::semibold(12.5) } else { crate::theme::regular(12.5) },
        radius: 5,
        height: 26.0,
        pad_x: 7.0,
        min_w: 28.0,
    };
    drawn(ui, label, name, &look, Some(on))
}

/// Secondary action button (outlined).
pub fn action(ui: &mut Ui, pal: &Pal, label: &str, width: Option<f32>) -> Response {
    let look = Look {
        fill: pal.panel,
        fill_hover: pal.hover,
        stroke: Stroke::new(1.0_f32, pal.line),
        text: pal.text,
        text_hover: pal.text,
        font: crate::theme::regular(13.0),
        radius: 6,
        height: 32.0,
        pad_x: 14.0,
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
        radius: 6,
        height: 32.0,
        pad_x: 14.0,
        min_w: width.unwrap_or(0.0),
    };
    button(ui, label, &look)
}

/// Roomier rows for a menu; call it first inside the menu.
pub fn menu_rows(ui: &mut Ui) {
    ui.set_min_width(200.0);
    ui.spacing_mut().interact_size.y = 26.0;
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding.x = 8.0;
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_stroke = Stroke::NONE;
    w.hovered.bg_stroke = Stroke::NONE;
}

/// The tick sits on the right, so every label in a menu starts at the same edge.
pub fn check_item(ui: &mut Ui, on: bool, label: &str, shortcut: &str) -> Response {
    let right = if on { format!("{shortcut}   \u{2714}").trim_start().to_string() } else { shortcut.to_string() };
    let resp = ui.add(egui::Button::new(label).shortcut_text(right));
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, label));
    resp
}

/// Settings pages: taller rows, and outlined check boxes that stand out from the page.
pub fn form(ui: &mut Ui, pal: &Pal) {
    ui.spacing_mut().interact_size.y = 26.0;
    ui.spacing_mut().item_spacing = vec2(10.0, 5.0);
    ui.spacing_mut().icon_spacing = 7.0;
    ui.spacing_mut().icon_width = 16.0;
    let edge = Stroke::new(1.0_f32, pal.dim.lerp_to_gamma(pal.panel, 0.25));
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_fill = pal.panel;
    w.inactive.weak_bg_fill = pal.panel;
    w.inactive.bg_stroke = edge;
    w.hovered.bg_stroke = edge;
}

/// Centred grey text that wraps at `width`, for use inside a centred layout.
pub fn note(ui: &mut Ui, pal: &Pal, text: &str, size: f32, width: f32) {
    let side = ((ui.available_width() - width) / 2.0).max(0.0) as i8;
    egui::Frame::new().inner_margin(egui::Margin::symmetric(side, 0)).show(ui, |ui| {
        ui.add(egui::Label::new(egui::RichText::new(text).font(crate::theme::regular(size)).color(pal.dim)).wrap());
    });
}

/// A square icon button (Segoe icon glyph).
pub fn icon_button(ui: &mut Ui, pal: &Pal, glyph: &'static str, size: Vec2, hover_fill: Color32, tip: &str) -> Response {
    drawn_icon(ui, pal, glyph, size, hover_fill, tip, None)
}

/// An icon button that stays lit while `on`.
pub fn icon_toggle(ui: &mut Ui, pal: &Pal, glyph: &'static str, size: Vec2, tip: &str, on: bool) -> Response {
    drawn_icon(ui, pal, glyph, size, pal.hover, tip, Some(on))
}

fn drawn_icon(ui: &mut Ui, pal: &Pal, glyph: &'static str, size: Vec2, hover_fill: Color32, tip: &str, on: Option<bool>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let lit = on == Some(true);
    if lit || resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, if lit { pal.line2 } else { hover_fill });
    }
    let color = if lit || resp.hovered() { pal.text } else { pal.dim };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, crate::theme::icon(glyph), crate::theme::icons(14.0), color);
    accessible(ui, &resp, rect, 6.0, if on.is_some() { WidgetType::SelectableLabel } else { WidgetType::Button }, tip, on);
    resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
}

/// A label with a chevron that opens a short list (the Size and Modified filters).
pub fn dropdown(ui: &mut Ui, pal: &Pal, label: &str, on: bool) -> Response {
    let font = if on { crate::theme::semibold(13.0) } else { crate::theme::regular(13.0) };
    let text = if on { pal.text } else { pal.dim };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text);
    let w = galley.size().x + 10.0 + 6.0 + 9.0 + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let r = CornerRadius::same(6);
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, r, if on { pal.line2 } else { pal.hover });
    }
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + 10.0, y), galley, text);
    let chevron = egui::pos2(rect.right() - 14.5, rect.center().y);
    ui.painter().text(chevron, Align2::CENTER_CENTER, crate::theme::icon("\u{E70D}"), crate::theme::icons(8.0), pal.dim);
    accessible(ui, &resp, rect, r, WidgetType::ComboBox, label, None);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Dim the rest of the window and swallow clicks while a dialog is open.
/// Show this just before the dialog; put the dialog on [`egui::Order::Foreground`] so it stays above.
pub fn modal_backdrop(ctx: &egui::Context, pal: &Pal, id: &'static str) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id)).order(egui::Order::Middle).fixed_pos(screen.min).movable(false).interactable(true).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        let alpha = if pal.dark { 0x80 } else { 0x40 };
        ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(alpha));
    });
}
