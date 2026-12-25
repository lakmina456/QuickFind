//! Colours, accents and fonts, taken from the QuickFind light/dark tokens.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub raised: Color32,
    pub text: Color32,
    pub dim: Color32,
    /// Accent for text, rings and borders.
    pub accent: Color32,
    /// Accent for filled buttons.
    pub accent_fill: Color32,
    pub accent_soft: Color32,
    pub accent_ink: Color32,
    pub on_accent: Color32,
    pub sel: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub line2: Color32,
    pub hl: Color32,
    pub hl_ink: Color32,
    pub danger: Color32,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// id, label, then (light, dark) pairs for: accent, fill, ink, soft, on-accent.
/// Accent id, label, and five (light, dark) colour pairs.
pub type Accent = (&'static str, &'static str, [(Color32, Color32); 5]);

pub const ACCENTS: [Accent; 5] = [
    (
        "blue",
        "Blue",
        [
            (c(0x1F, 0x57, 0xD1), c(0x7F, 0xA8, 0xFF)),
            (c(0x2A, 0x62, 0xE0), c(0x6B, 0x9B, 0xFF)),
            (c(0x1A, 0x47, 0xB3), c(0xA9, 0xC4, 0xFF)),
            (c(0xE3, 0xEC, 0xFF), c(0x1B, 0x2A, 0x4D)),
            (c(0xFF, 0xFF, 0xFF), c(0x06, 0x12, 0x2B)),
        ],
    ),
    (
        "slate",
        "Slate",
        [
            (c(0x47, 0x55, 0x69), c(0x9A, 0xA4, 0xB2)),
            (c(0x4A, 0x5A, 0x70), c(0x8A, 0x96, 0xA8)),
            (c(0x34, 0x40, 0x52), c(0xC0, 0xC8, 0xD4)),
            (c(0xE8, 0xEC, 0xF1), c(0x2A, 0x32, 0x3E)),
            (c(0xFF, 0xFF, 0xFF), c(0x0E, 0x12, 0x18)),
        ],
    ),
    (
        "violet",
        "Violet",
        [
            (c(0x6D, 0x28, 0xD9), c(0xA0, 0x8F, 0xD4)),
            (c(0x7C, 0x3A, 0xED), c(0x9B, 0x8A, 0xE8)),
            (c(0x5B, 0x21, 0xB6), c(0xC4, 0xB5, 0xFD)),
            (c(0xED, 0xE9, 0xFE), c(0x3A, 0x33, 0x54)),
            (c(0xFF, 0xFF, 0xFF), c(0x12, 0x0A, 0x28)),
        ],
    ),
    (
        "orange",
        "Orange",
        [
            (c(0xC2, 0x41, 0x0C), c(0xD4, 0x9A, 0x6A)),
            (c(0xEA, 0x58, 0x0C), c(0xE0, 0xA8, 0x70)),
            (c(0x9A, 0x34, 0x12), c(0xF5, 0xD0, 0xA9)),
            (c(0xFF, 0xED, 0xD5), c(0x3D, 0x28, 0x14)),
            (c(0xFF, 0xFF, 0xFF), c(0x1A, 0x0E, 0x06)),
        ],
    ),
    (
        "teal",
        "Teal",
        [
            (c(0x0F, 0x76, 0x6E), c(0x4A, 0x9B, 0x94)),
            (c(0x14, 0x8A, 0x80), c(0x5A, 0xB0, 0xA8)),
            (c(0x0D, 0x5C, 0x56), c(0x99, 0xE0, 0xD8)),
            (c(0xCC, 0xF2, 0xEF), c(0x16, 0x3A, 0x36)),
            (c(0xFF, 0xFF, 0xFF), c(0x06, 0x16, 0x14)),
        ],
    ),
];

pub fn pal(dark: bool, accent_id: &str) -> Pal {
    let a = ACCENTS.iter().find(|a| a.0 == accent_id).unwrap_or(&ACCENTS[0]);
    let pick = |p: (Color32, Color32)| if dark { p.1 } else { p.0 };
    let blue = a.0 == "blue";
    let soft = pick(a.2[3]);
    if dark {
        Pal {
            dark,
            bg: c(0x17, 0x18, 0x1A),
            panel: c(0x1D, 0x1E, 0x21),
            panel2: c(0x26, 0x27, 0x2B),
            raised: c(0x26, 0x27, 0x2B),
            text: c(0xEC, 0xED, 0xEE),
            dim: c(0xA0, 0xA2, 0xA8),
            accent: pick(a.2[0]),
            accent_fill: pick(a.2[1]),
            accent_soft: soft,
            accent_ink: pick(a.2[2]),
            on_accent: pick(a.2[4]),
            sel: if blue { c(0x28, 0x35, 0x50) } else { soft },
            hover: c(0x27, 0x28, 0x2C),
            line: c(0x38, 0x3A, 0x3F),
            line2: c(0x2E, 0x30, 0x34),
            hl: c(0x54, 0x46, 0x1C),
            hl_ink: c(0xFF, 0xE9, 0xA8),
            danger: c(0xC4, 0x2B, 0x1C),
        }
    } else {
        Pal {
            dark,
            bg: c(0xF5, 0xF5, 0xF6),
            panel: c(0xFF, 0xFF, 0xFF),
            panel2: c(0xF7, 0xF7, 0xF8),
            raised: c(0xF7, 0xF7, 0xF8),
            text: c(0x1A, 0x1B, 0x1E),
            dim: c(0x5F, 0x61, 0x68),
            accent: pick(a.2[0]),
            accent_fill: pick(a.2[1]),
            accent_soft: soft,
            accent_ink: pick(a.2[2]),
            on_accent: pick(a.2[4]),
            sel: if blue { c(0xE6, 0xEE, 0xFF) } else { soft },
            hover: c(0xF1, 0xF1, 0xF3),
            line: c(0xD9, 0xDA, 0xDE),
            line2: c(0xE8, 0xE8, 0xEB),
            hl: c(0xFF, 0xE7, 0xA0),
            hl_ink: c(0x3B, 0x2A, 0x00),
            danger: c(0xC4, 0x2B, 0x1C),
        }
    }
}

pub fn apply(ctx: &egui::Context, dark: bool, accent_id: &str) {
    let p = pal(dark, accent_id);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.raised;
    v.faint_bg_color = p.panel2;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.hyperlink_color = p.accent;
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    let shade = Color32::from_black_alpha(if dark { 110 } else { 38 });
    v.window_shadow = egui::Shadow { offset: [0, 10], blur: 32, spread: 0, color: shade };
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: shade };
    let r = CornerRadius::same(4);
    let w = &mut v.widgets;
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = r;
        s.fg_stroke = Stroke::new(1.0_f32, p.text);
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.inactive.weak_bg_fill = p.panel2;
    w.inactive.bg_fill = p.line;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_fill = p.accent_soft;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_fill = p.hover;
    ctx.set_visuals(v);
    // The scroll handle takes the quiet widget colours, not the text colour.
    ctx.all_styles_mut(|s| s.spacing.scroll.foreground_color = false);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("quickfind-pal"), p));
}

pub fn get(ctx: &egui::Context) -> Pal {
    ctx.data(|d| d.get_temp(egui::Id::new("quickfind-pal"))).unwrap_or_else(|| pal(false, "blue"))
}

// ---- fonts (Segoe UI on Windows, Instrument Sans elsewhere; JetBrains Mono; Segoe icons) ----

pub const SEMIBOLD: &str = "is-semibold";
pub const BOLD: &str = "is-bold";
pub const ICONS: &str = "mdl2";

/// Set once at start-up when neither Segoe icon font is on this computer (Linux, macOS).
pub static NO_SEGOE_ICONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The character to draw for a Segoe icon code: the code itself, or its nearest match in the icon
/// fonts bundled with egui.
pub fn icon(code: &'static str) -> &'static str {
    if !NO_SEGOE_ICONS.load(std::sync::atomic::Ordering::Relaxed) {
        return code;
    }
    match code {
        "\u{E706}" => "\u{2600}",              // light theme
        "\u{E708}" => "\u{1F319}",             // dark theme
        "\u{E70D}" => "\u{23F7}",              // chevron down
        "\u{E710}" => "\u{2795}",              // add
        "\u{E711}" | "\u{E8BB}" => "\u{2716}", // clear, close
        "\u{E713}" => "\u{2699}",              // settings
        "\u{E721}" => "\u{1F50D}",             // search
        "\u{E72E}" => "\u{1F512}",             // lock
        "\u{E734}" => "\u{2606}",              // star
        "\u{E735}" => "\u{2605}",              // filled star
        "\u{E7F4}" => "\u{1F5A5}",             // computer
        "\u{E8FD}" => "\u{2630}",              // list
        "\u{E90D}" => "\u{25E8}",              // right pane
        "\u{E921}" => "\u{1F5D5}",             // minimize
        "\u{E922}" => "\u{1F5D6}",             // maximize
        "\u{E923}" => "\u{1F5D7}",             // restore
        "\u{EDA2}" => "\u{1F5B4}",             // drive
        other => other,
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}
