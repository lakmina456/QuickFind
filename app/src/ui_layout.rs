//! The frame layout: title bar, sidebar, main column (tabs, search card, pills, results | inspector).

use super::App;
use crate::table::{RowAction, TableView};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Margin, Rect, RichText, Stroke, StrokeKind, UiBuilder};
use std::sync::atomic::Ordering;

const SIDEBAR_W: f32 = 216.0;
const INSPECTOR_W: f32 = 313.0;

impl App {
    /// Re-read the drive list shown in the sidebar.
    pub(super) fn refresh_drives(&mut self) {
        self.drive_labels = crate::scan::active_roots().into_iter().map(|r| (r.clone(), crate::sysinfo::volume_label(&r))).collect();
    }

    /// Title and message for the empty results card, by what the search and index are doing.
    fn overlay(&self) -> Option<(String, String)> {
        if !self.ids.is_empty() || self.shown_serial < self.serial {
            return None;
        }
        let indexed = self.indexed_count();
        let running = self.progress.running.load(Ordering::Relaxed);
        let loaded = self.index.read().ready;
        let q = self.query.trim();
        if running && indexed == 0 {
            return Some((
                "Reading your drives".into(),
                "QuickFind is making a list of every file name on your drives. You can search as soon as the first pass finishes.".into(),
            ));
        }
        if !loaded && indexed == 0 {
            return Some(("Loading the saved file list".into(), "This takes a moment after each start\u{2026}".into()));
        }
        if indexed > 0 {
            return Some(if self.opts.regex && !q.is_empty() && self.error.is_some() {
                (
                    "That regular expression isn't valid".into(),
                    "Check for an unclosed bracket or group, or turn off .* to search for the text literally.".into(),
                )
            } else if !q.is_empty() {
                (format!("No matches for \u{201c}{q}\u{201d}"), "Try fewer characters, or turn on Path to match folder names too.".into())
            } else {
                ("Nothing matches these filters".into(), "Try a wider size or date range, or another file type.".into())
            });
        }
        if !running && loaded && indexed == 0 {
            return Some(("No index yet".into(), "Use Tools \u{2192} Rebuild Index if scanning never starts.".into()));
        }
        None
    }

    pub(super) fn layout(&mut self, ctx: &egui::Context) {
        let pal = theme::get(ctx);
        if !self.progress.running.load(Ordering::Relaxed) {
            self.prev_total = self.indexed_count();
        }
        egui::TopBottomPanel::top("title")
            .exact_height(super::bar::TITLE_H)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pal.bg))
            .show(ctx, |ui| {
                self.title_bar(ui, ctx);
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, pal.line));
            });
        if self.status_bar {
            egui::TopBottomPanel::bottom("status")
                .exact_height(28.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(16, 0)))
                .show(ctx, |ui| {
                    let r = ui.max_rect();
                    ui.painter().hline(r.x_range().expand(16.0), r.top() - 0.5, Stroke::new(1.0_f32, pal.line));
                    self.status(ui);
                });
        }
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pal.bg).inner_margin(Margin { left: 8, right: 8, top: 14, bottom: 8 }))
            .show(ctx, |ui| self.sidebar(ui, ctx));

        let mut actions = Vec::new();
        let terms = self.highlight_terms();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.panel)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let edge = ui.max_rect();
            ui.painter().vline(edge.left() + 0.5, edge.y_range(), Stroke::new(1.0_f32, pal.line2));
            egui::Frame::new().inner_margin(Margin { left: 16, right: 12, top: 12, bottom: 10 }).show(ui, |ui| {
                if self.tabs.len() > 1 {
                    self.tab_bar(ui, &pal);
                    ui.add_space(8.0);
                }
                self.search_row(ui);
                ui.add_space(8.0);
                self.filter_row(ui);
            });
            let rect = ui.available_rect_before_wrap();
            let split = if self.settings.preview { rect.right() - INSPECTOR_W } else { rect.right() };
            let left = Rect::from_min_max(pos2(rect.left() + 1.0, rect.top()), pos2(split, rect.bottom()));
            let overlay = self.overlay();

            ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0_f32, pal.line2));
            ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(left));
                if let Some((title, message)) = &overlay {
                    ui.vertical_centered(|ui| {
                        ui.add_space((left.height() * 0.4 - 60.0).max(20.0));
                        ui.label(RichText::new(title).font(theme::semibold(17.0)).color(pal.text));
                        ui.add_space(6.0);
                        widgets::note(ui, &pal, message, 13.0, 400.0_f32.min(left.width() - 40.0));
                        ui.add_space(16.0);
                        if self.has_active_search() && widgets::action(ui, &pal, "Clear search and filters", None).clicked() {
                            self.query.clear();
                            self.filter = 0;
                            self.size_f = 0;
                            self.date_f = 0;
                            self.location = None;
                            self.settings.content_search = false;
                        }
                    });
                } else {
                    let idx = self.index.read();
                    let ids: &[u32] = if self.ids_epoch == idx.epoch { &self.ids } else { &[] };
                    let view = TableView {
                        index: &idx,
                        ids,
                        selected: &self.selected,
                        sort: self.sort,
                        ascending: self.ascending,
                        columns: self.columns,
                        scroll_to: self.scroll_to.take(),
                        pal,
                        row_h: if self.settings.compact { 28.0 } else { 36.0 },
                        terms: &terms,
                        icons: &self.icons,
                        layout_gen: self.ext.table_gen,
                    };
                    view.show(ui, &mut actions);
                }
            });
            if self.settings.preview {
                let right = Rect::from_min_max(pos2(split, rect.top()), rect.max);
                ui.painter().vline(split + 0.5, rect.y_range(), Stroke::new(1.0_f32, pal.line2));
                let inner = Rect::from_min_max(right.min + vec2(17.0, 16.0), right.max - vec2(16.0, 0.0));
                ui.allocate_new_ui(UiBuilder::new().max_rect(inner), |ui| self.inspector(ui));
            }
        });
        for a in actions {
            self.apply(ctx, a);
        }
        // 1px window border (the window has no system frame)
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window-border")));
            p.rect_stroke(ctx.screen_rect().shrink(0.5), 0.0, Stroke::new(1.0_f32, pal.line), StrokeKind::Inside);
        }
    }
}

#[allow(dead_code)]
fn _unused(_: RowAction) {}
