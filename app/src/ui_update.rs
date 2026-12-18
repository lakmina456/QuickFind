//! The update badge in the title bar and the Software Update window.

use super::App;
use crate::platform::human_size;
use crate::theme::{self, Pal};
use crate::update::{Status, CURRENT};
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, CursorIcon, Sense, Stroke, StrokeKind};
use std::time::Instant;

enum Action {
    Download,
    Install,
    Retry,
    Skip(String),
    Open(String),
    Close,
}

impl App {
    /// Start a check the user asked for and show its result.
    pub(super) fn check_for_updates(&mut self) {
        self.updater.check();
        self.show_update = true;
    }

    /// Small pill next to the caption buttons; only there while an update is on offer.
    pub(super) fn update_badge(&mut self, ui: &mut egui::Ui, pal: &Pal) {
        let label = match self.updater.status() {
            Status::Available(r) if r.version != self.settings.skip_version => format!("Update {}", r.version),
            Status::Failed { release: Some(r), .. } if r.version != self.settings.skip_version => format!("Update {}", r.version),
            Status::Downloading { got, total, .. } => {
                let pct = (got * 100).checked_div(total).unwrap_or(0).min(100);
                format!("Downloading {pct}%")
            }
            Status::Ready { .. } => "Restart to update".into(),
            _ => return,
        };
        ui.add_space(8.0);
        let font = theme::semibold(12.5);
        let galley = ui.painter().layout_no_wrap(label, font, pal.accent_ink);
        let size = vec2(galley.size().x + 34.0, 26.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let fill = if resp.hovered() { pal.accent_soft.gamma_multiply(1.25) } else { pal.accent_soft };
        let r = CornerRadius::same(13);
        ui.painter().rect_filled(rect, r, fill);
        ui.painter().rect_stroke(rect, r, Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.55)), StrokeKind::Inside);
        ui.painter().circle_filled(pos2(rect.left() + 14.0, rect.center().y), 3.5, pal.accent);
        let name = galley.text().to_string();
        ui.painter().galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, pal.accent_ink);
        crate::widgets::accessible(ui, &resp, rect, 13, egui::WidgetType::Button, &name, None);
        if resp.on_hover_text("A new version of QuickFind is available").on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.show_update = true;
        }
        ui.add_space(6.0);
    }

    pub(super) fn update_window(&mut self, ctx: &egui::Context) {
        if !self.show_update {
            return;
        }
        let pal = theme::get(ctx);
        let st = self.updater.status();
        let mut open = true;
        let mut act = None;
        egui::Window::new("Software Update")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(440.0);
                let dim = |t: String| egui::RichText::new(t).font(theme::regular(12.5)).color(pal.dim);
                let title = |t: String| egui::RichText::new(t).font(theme::semibold(17.0)).color(pal.text);
                match &st {
                    Status::Idle | Status::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Checking for updates\u{2026}");
                        });
                    }
                    Status::UpToDate => {
                        ui.label(title("You're up to date".into()));
                        ui.add_space(4.0);
                        ui.label(dim(format!("QuickFind {CURRENT} is the latest version.")));
                        ui.add_space(12.0);
                        if widgets::action(ui, &pal, "Close", None).clicked() {
                            act = Some(Action::Close);
                        }
                    }
                    Status::Failed { error, release: None } => {
                        ui.label(title("Couldn't check for updates".into()));
                        ui.add_space(4.0);
                        ui.label(dim(error.clone()));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if widgets::primary(ui, &pal, "Try again", None).clicked() {
                                act = Some(Action::Retry);
                            }
                            ui.add_space(8.0);
                            if widgets::action(ui, &pal, "Close", None).clicked() {
                                act = Some(Action::Close);
                            }
                        });
                    }
                    Status::Available(r)
                    | Status::Failed { release: Some(r), .. }
                    | Status::Downloading { release: r, .. }
                    | Status::Ready { release: r, .. } => {
                        ui.label(title(format!("QuickFind {} is available", r.version)));
                        ui.add_space(2.0);
                        let when = if r.date.is_empty() { String::new() } else { format!("  \u{b7}  released {}", r.date) };
                        ui.label(dim(format!("You have {CURRENT}{when}")));
                        ui.add_space(10.0);
                        egui::Frame::new().fill(pal.bg).stroke(Stroke::new(1.0_f32, pal.line)).corner_radius(10).inner_margin(12).show(
                            ui,
                            |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                                    ui.label(egui::RichText::new(&r.notes).font(theme::regular(13.0)).color(pal.text));
                                });
                            },
                        );
                        ui.add_space(12.0);
                        if let Status::Failed { error, .. } = &st {
                            ui.label(egui::RichText::new(error).font(theme::regular(12.5)).color(pal.danger));
                            ui.add_space(8.0);
                        }
                        match &st {
                            Status::Downloading { got, total, .. } => {
                                let frac = if *total > 0 { *got as f32 / *total as f32 } else { 0.0 };
                                ui.add(egui::ProgressBar::new(frac).desired_height(6.0).fill(pal.accent));
                                ui.add_space(4.0);
                                ui.label(dim(format!("Downloading\u{2026} {} of {}", human_size(*got), human_size(*total))));
                                ui.add_space(10.0);
                                if widgets::action(ui, &pal, "Hide", None).clicked() {
                                    act = Some(Action::Close);
                                }
                            }
                            Status::Ready { .. } => {
                                ui.label(dim("Downloaded and verified. QuickFind will close, update and start again.".into()));
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    if widgets::primary(ui, &pal, "Restart and update", None).clicked() {
                                        act = Some(Action::Install);
                                    }
                                    ui.add_space(8.0);
                                    if widgets::action(ui, &pal, "Later", None).clicked() {
                                        act = Some(Action::Close);
                                    }
                                });
                            }
                            _ => {
                                ui.horizontal(|ui| {
                                    if r.asset.is_some() {
                                        let label = if matches!(st, Status::Failed { .. }) { "Try again" } else { "Download and install" };
                                        if widgets::primary(ui, &pal, label, None).clicked() {
                                            act = Some(Action::Download);
                                        }
                                    } else if widgets::primary(ui, &pal, "Open download page", None).clicked() {
                                        act = Some(Action::Open(r.page.clone()));
                                    }
                                    ui.add_space(8.0);
                                    if r.asset.is_some() && widgets::action(ui, &pal, "Release page", None).clicked() {
                                        act = Some(Action::Open(r.page.clone()));
                                    }
                                    ui.add_space(8.0);
                                    if widgets::action(ui, &pal, "Skip this version", None).clicked() {
                                        act = Some(Action::Skip(r.version.clone()));
                                    }
                                });
                            }
                        }
                    }
                }
            });
        if !open {
            act = Some(Action::Close);
        }
        match act {
            Some(Action::Download) => self.updater.download(),
            Some(Action::Install) => match self.updater.install() {
                Ok(()) => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => self.message = Some((e, Instant::now())),
            },
            Some(Action::Retry) => self.updater.check(),
            Some(Action::Skip(v)) => {
                self.settings.skip_version = v;
                self.save_settings();
                self.show_update = false;
            }
            Some(Action::Open(url)) => crate::platform::open(&url),
            Some(Action::Close) => self.show_update = false,
            None => {}
        }
    }
}
