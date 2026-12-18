//! The launcher: a compact search box with the top 8 results, opened by the global hotkey.
//! Enter opens the selected file, Ctrl+Enter shows it in its folder, Tab expands to the full
//! window with the same search, Esc (or clicking elsewhere) hides it.

use super::{open, App};
use crate::platform::open_path;
use crate::theme;
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Align2, Key, Margin, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind};
use std::sync::atomic::{AtomicBool, Ordering};

pub const SIZE: egui::Vec2 = egui::Vec2::new(640.0, 440.0);
const ROWS: usize = 8;

/// Set by the hotkey: show the launcher on the next frame.
pub static LAUNCH_PENDING: AtomicBool = AtomicBool::new(false);
/// Set by the tray icon while the launcher is the current view: go back to the full window.
pub static EXPAND_PENDING: AtomicBool = AtomicBool::new(false);
/// The launcher is on screen, so the hotkey hides it.
pub static LAUNCHER_OPEN: AtomicBool = AtomicBool::new(false);

/// Hotkey pressed: hide the launcher if it is showing, otherwise size it, centre it on the monitor
/// under the mouse, and show it. Runs on the tray thread, so it only sends window commands.
pub fn on_hotkey(ctx: &egui::Context) {
    if LAUNCHER_OPEN.load(Ordering::Relaxed) {
        LAUNCHER_OPEN.store(false, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        crate::platform::trim_soon();
        return;
    }
    crate::dialog_jump::remember_foreground();
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SIZE));
    if let Some([l, t, r, b]) = crate::platform::cursor_work_area() {
        let ppp = ctx.pixels_per_point().max(0.5);
        let (w, h) = ((r - l) as f32 / ppp, (b - t) as f32 / ppp);
        let x = l as f32 / ppp + (w - SIZE.x) / 2.0;
        let y = t as f32 / ppp + (h - SIZE.y) * 0.3;
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(x, y)));
    }
    crate::telemetry::count(crate::telemetry::Event::Launcher);
    LAUNCH_PENDING.store(true, Ordering::Relaxed);
    LAUNCHER_OPEN.store(true, Ordering::Relaxed);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

/// Where the launcher stands, kept on the app.
#[derive(Default)]
pub struct Launcher {
    pub on: bool,
    focus_box: bool,
    had_focus: bool,
    selected: usize,
    /// The full window's place before the launcher took over, to go back to it.
    full: Option<Rect>,
}

impl App {
    /// Runs the launcher for this frame. Returns false when the full window should be drawn.
    pub(super) fn launcher_frame(&mut self, ctx: &egui::Context) -> bool {
        if LAUNCH_PENDING.swap(false, Ordering::Relaxed) {
            self.launch.on = true;
            self.launch.focus_box = true;
            self.launch.had_focus = false;
            self.launch.selected = 0;
        }
        let expand = EXPAND_PENDING.swap(false, Ordering::Relaxed);
        if !self.launch.on {
            self.launch.full = ctx.input(|i| i.viewport().outer_rect);
            return false;
        }
        if expand {
            self.expand(ctx);
            return false;
        }
        // Clicking elsewhere hides the launcher, like the Start menu.
        match ctx.input(|i| i.viewport().focused) {
            Some(true) => self.launch.had_focus = true,
            Some(false) if self.launch.had_focus => {
                self.hide_launcher(ctx);
                return true;
            }
            _ => {}
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_launcher(ctx);
            return true;
        }
        let shown = self.ids.len().min(ROWS);
        let (tab, up, down, enter, esc, ctrl) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Tab),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.modifiers.command,
            )
        });
        if tab {
            self.expand(ctx);
            return false;
        }
        if esc {
            self.hide_launcher(ctx);
            return true;
        }
        if down && shown > 0 {
            self.launch.selected = (self.launch.selected + 1).min(shown - 1);
        }
        if up {
            self.launch.selected = self.launch.selected.saturating_sub(1);
        }
        if self.launch.selected >= shown {
            self.launch.selected = 0;
        }
        if enter && shown > 0 {
            self.launch_open(ctx, self.ids[self.launch.selected], ctrl);
            return true;
        }
        self.launcher_ui(ctx, shown);
        true
    }

    fn launch_open(&mut self, ctx: &egui::Context, id: u32, in_folder: bool) {
        let path = self.entry_text(id, 0);
        if !in_folder && crate::dialog_jump::active() {
            let is_dir = self.index.read().entries.get(id as usize).is_some_and(|e| e.is_dir());
            crate::dialog_jump::jump(&crate::dialog_jump::folder_for(&path, is_dir));
            self.hide_launcher(ctx);
            return;
        }
        if in_folder {
            open_path(&path);
        } else {
            open(&path);
        }
        self.hide_launcher(ctx);
    }

    fn hide_launcher(&mut self, ctx: &egui::Context) {
        crate::dialog_jump::forget();
        LAUNCHER_OPEN.store(false, Ordering::Relaxed);
        self.launch.had_focus = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        crate::platform::trim_soon();
    }

    /// Back to the full window, keeping the search.
    fn expand(&mut self, ctx: &egui::Context) {
        self.launch.on = false;
        LAUNCHER_OPEN.store(false, Ordering::Relaxed);
        match self.launch.full {
            Some(r) if r.width() > SIZE.x && r.height() > SIZE.y => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(r.size()));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(r.min));
            }
            _ => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1280.0, 820.0))),
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if !self.ids.is_empty() {
            let pick = self.ids[self.launch.selected.min(self.ids.len() - 1)];
            self.selected.clear();
            self.selected.insert(pick);
        }
        self.focus_search = true;
    }

    fn launcher_ui(&mut self, ctx: &egui::Context, shown: usize) {
        let pal = theme::get(ctx);
        let frame = egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0_f32, pal.line)).inner_margin(Margin::same(0));
        let mut clicked: Option<(u32, bool)> = None;
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // Search box, 52 px.
            egui::Frame::new().inner_margin(Margin { left: 18, right: 18, top: 10, bottom: 10 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("\u{E721}").font(theme::icons(16.0)).color(pal.dim));
                    ui.add_space(10.0);
                    let id = egui::Id::new("launcher-box");
                    let edit = egui::TextEdit::singleline(&mut self.query)
                        .id(id)
                        .hint_text("Search files and folders")
                        .font(theme::regular(17.0))
                        .frame(false)
                        .desired_width(ui.available_width());
                    let resp = ui.add(edit);
                    if self.launch.focus_box {
                        resp.request_focus();
                        self.launch.focus_box = false;
                    }
                    if resp.changed() {
                        self.launch.selected = 0;
                    }
                });
            });
            let r = ui.max_rect();
            ui.painter().hline(r.x_range(), ui.cursor().top(), Stroke::new(1.0_f32, pal.line));
            ui.add_space(4.0);
            // Up to 8 result rows, 44 px each.
            let terms = self.highlight_terms();
            let idx = self.index.read();
            for (n, &id) in self.ids.iter().take(shown).enumerate() {
                let Some(e) = idx.entries.get(id as usize) else { continue };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                let band = rect.shrink2(vec2(6.0, 1.0));
                let selected = n == self.launch.selected;
                if selected {
                    ui.painter().rect_filled(band, 8.0, pal.sel);
                    ui.painter().rect_filled(
                        Rect::from_min_size(band.min + vec2(0.0, 10.0), vec2(3.0, band.height() - 20.0)),
                        2.0,
                        pal.accent,
                    );
                } else if resp.hovered() {
                    ui.painter().rect_filled(band, 8.0, pal.hover);
                }
                let name = idx.name(e);
                let folder = idx.dir_path(e);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(18.0, 4.0))));
                child.horizontal(|ui| {
                    crate::table::draw_icon(ui, e, idx.extension(e), &pal, &self.icons);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        let job = crate::table::name_job(name, &terms, theme::regular(14.0), &pal);
                        ui.add(egui::Label::new(job).truncate().selectable(false));
                        let font = theme::regular(12.0);
                        let avail = (ui.available_width() - 8.0).max(24.0);
                        let short = ui.fonts(|f| {
                            crate::table::middle_ellipsis(folder, avail, |t| {
                                f.layout_no_wrap(t.to_string(), font.clone(), pal.dim).size().x
                            })
                        });
                        ui.add(egui::Label::new(RichText::new(short).font(font).color(pal.dim)).truncate().selectable(false));
                    });
                });
                widgets::accessible(
                    ui,
                    &resp,
                    band,
                    8.0,
                    egui::WidgetType::SelectableLabel,
                    &format!("{name}, in {folder}"),
                    Some(selected),
                );
                if resp.clicked() {
                    clicked = Some((id, ui.input(|i| i.modifiers.command)));
                }
            }
            drop(idx);
            if shown == 0 && !self.query.trim().is_empty() && self.shown_serial >= self.serial {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("No matches. Press Tab for the full window.").color(pal.dim)));
            }
            // Footer, 32 px, at the bottom.
            let full = ui.max_rect();
            let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - 32.0), full.max);
            ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(1.0_f32, pal.line));
            ui.painter().text(
                pos2(foot.left() + 18.0, foot.center().y),
                Align2::LEFT_CENTER,
                if crate::dialog_jump::active() {
                    "Enter go to folder in the dialog   Ctrl+Enter show in folder   Tab more results"
                } else {
                    "Enter open   Ctrl+Enter show in folder   Tab more results"
                },
                theme::regular(12.0),
                pal.dim,
            );
            let state = if self.progress.running.load(Ordering::Relaxed) { "indexing" } else { "up to date" };
            let count = format!("{} items \u{b7} {state}", crate::platform::thousands(self.indexed_count()));
            ui.painter().text(pos2(foot.right() - 18.0, foot.center().y), Align2::RIGHT_CENTER, count, theme::regular(12.0), pal.dim);
            ui.painter().rect_stroke(full, 0.0, Stroke::new(1.0_f32, pal.line), StrokeKind::Inside);
        });
        if let Some((id, in_folder)) = clicked {
            self.launch_open(ctx, id, in_folder);
        }
    }
}
