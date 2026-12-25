//! Left sidebar: locations with item counts, saved searches and the Index settings menu.

use super::App;
use crate::bookmarks;
use crate::platform::thousands;
use crate::theme::{self, Pal};
use eframe::egui::{self, pos2, vec2, Align, Align2, CursorIcon, Layout, Margin, RichText, Sense};
use std::sync::atomic::Ordering;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pal = theme::get(ctx);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(0.0);
            self.index_settings_link(ui, ctx, &pal);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    heading(ui, &pal, "Locations");
                    let counts = *crate::search::DRIVE_COUNTS.lock();
                    let total = crate::search::INDEXED.load(Ordering::Relaxed);
                    let all_text = if total > 0 { thousands(total) } else { String::new() };
                    if nav_row(ui, &pal, "\u{E7F4}", "All locations", &all_text, Some(self.location.is_none())).clicked() {
                        self.location = None;
                    }
                    let labels = self.drive_labels.clone();
                    for (root, label) in labels {
                        let letter = root.as_bytes().first().map(|b| b.to_ascii_lowercase()).unwrap_or(b'c');
                        let n = counts.get((letter.wrapping_sub(b'a')) as usize).copied().unwrap_or(0);
                        let text = if n > 0 { thousands(n) } else { String::new() };
                        let key = root.to_ascii_lowercase();
                        let on = self.location.as_deref() == Some(key.as_str());
                        if nav_row(ui, &pal, "\u{EDA2}", &label, &text, Some(on)).clicked() {
                            self.location = Some(key);
                        }
                    }
                    ui.add_space(18.0);
                    heading(ui, &pal, "Saved searches");
                    let marks = self.bookmarks.clone();
                    let mut open = None;
                    let mut edit: Option<(usize, u8)> = None;
                    for (i, b) in marks.iter().enumerate() {
                        let glyph = if b.pinned { "\u{E735}" } else { "\u{E734}" };
                        let hint = if i < 9 { format!("Ctrl+{}", i + 1) } else { String::new() };
                        let resp = nav_row(ui, &pal, glyph, &b.name, &hint, None);
                        if resp.clicked() {
                            open = Some(b.clone());
                        }
                        resp.context_menu(|ui| {
                            crate::widgets::menu_rows(ui);
                            let actions =
                                [(if b.pinned { "Unpin" } else { "Pin to top" }, 0u8), ("Move up", 1), ("Move down", 2), ("Remove", 3)];
                            for (label, code) in actions {
                                if ui.button(label).clicked() {
                                    edit = Some((i, code));
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    if let Some((i, code)) = edit {
                        match code {
                            0 => bookmarks::toggle_pin(&mut self.bookmarks, i),
                            1 | 2 => bookmarks::nudge(&mut self.bookmarks, i, code == 1),
                            _ => bookmarks::remove(&mut self.bookmarks, i),
                        }
                    }
                    if let Some(b) = open {
                        self.query = b.query;
                        self.filter = b.filter;
                        self.focus_search = true;
                    }
                    if marks.is_empty() {
                        egui::Frame::new().inner_margin(Margin::symmetric(10, 2)).show(ui, |ui| {
                            let hint = RichText::new("Bookmark a search with the star in the search bar.");
                            ui.add(egui::Label::new(hint.font(theme::regular(12.0)).color(pal.dim)).wrap());
                        });
                    }
                });
            });
        });
    }

    /// "Index settings" link with a menu of indexing options.
    fn index_settings_link(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &Pal) {
        let resp = nav_row(ui, pal, "\u{E713}", "Index settings", "", None);
        let id = egui::Id::new("index-settings-popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        egui::popup::popup_above_or_below_widget(
            ui,
            id,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(300.0);
                self.index_menu(ui, ctx);
            },
        );
    }

    /// Rebuild + indexing toggles (used by the sidebar link and the Tools menu).
    pub(super) fn index_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::widgets::menu_rows(ui);
        if ui.button("Rebuild index").clicked() {
            self.settings.apply_rules();
            crate::startup::rebuild(self.index.clone(), self.progress.clone(), ctx.clone());
            ui.close_menu();
        }
        ui.separator();
        let mut ch = false;
        ch |= menu_check(ui, &mut self.settings.junk, "Exclude system junk (Temp, Recycle Bin, ~$\u{2026})");
        ch |= menu_check(ui, &mut self.settings.include_extra, "Index USB / removable and network drives");
        if ch {
            self.settings.apply_rules();
            self.refresh_drives();
            self.save_settings();
            self.message = Some(("Rebuild the index to apply".into(), std::time::Instant::now()));
        }
    }
}

/// A tickable menu row. Returns true when it was flipped.
fn menu_check(ui: &mut egui::Ui, v: &mut bool, label: &str) -> bool {
    let hit = crate::widgets::check_item(ui, *v, label, "").clicked();
    *v ^= hit;
    hit
}

fn heading(ui: &mut egui::Ui, pal: &Pal, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(text).font(theme::semibold(12.0)).color(pal.dim));
    });
    ui.add_space(5.0);
}

/// One sidebar row: icon, label, count. `selected` is None for rows that only run something.
pub(super) fn nav_row(
    ui: &mut egui::Ui,
    pal: &Pal,
    glyph: &'static str,
    label: &str,
    count: &str,
    selected: Option<bool>,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let on = selected == Some(true);
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, if on { pal.line2 } else { pal.hover });
    }
    let y = rect.center().y;
    let icon = if on { pal.text } else { pal.dim };
    ui.painter().text(pos2(rect.left() + 18.0, y), Align2::CENTER_CENTER, theme::icon(glyph), theme::icons(14.0), icon);
    let mut right = rect.right() - 10.0;
    if !count.is_empty() {
        let r = ui.painter().text(pos2(right, y), Align2::RIGHT_CENTER, count, theme::regular(12.0), pal.dim);
        right = r.left() - 8.0;
    }
    let left = rect.left() + if glyph.is_empty() { 10.0 } else { 34.0 };
    let font = if on { theme::semibold(13.0) } else { theme::regular(13.0) };
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, pal.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(20.0));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(left, y - galley.size().y / 2.0), galley, pal.text);
    let name = if count.is_empty() { label.to_string() } else { format!("{label}, {count}") };
    let role = if selected.is_some() { egui::WidgetType::SelectableLabel } else { egui::WidgetType::Button };
    crate::widgets::accessible(ui, &resp, rect.shrink(1.0), 6.0, role, &name, selected);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
