//! The menus in the title bar (File, Edit, View, Search, Bookmarks, History, Tools, Help) and export.

use super::{App, APP_NAME};
use crate::bookmarks;
use crate::filters::FILTERS;
use crate::platform::thousands;
use crate::theme;
use eframe::egui;
use std::time::Instant;

impl App {
    pub(super) fn menus(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // The bar is as tall as its buttons, so the titles line up with the app name.
        ui.spacing_mut().interact_size.y = 27.0;
        egui::menu::bar(ui, |ui| {
            ui.spacing_mut().button_padding = egui::vec2(9.0, 5.0);
            ui.menu_button("File", |ui| {
                crate::widgets::menu_rows(ui);
                if ui.button("Export\u{2026}").clicked() {
                    ui.close_menu();
                    self.export();
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                crate::widgets::menu_rows(ui);
                let undo = crate::undo::label();
                if ui
                    .add_enabled(undo.is_some(), egui::Button::new(undo.unwrap_or_else(|| "Undo".into())).shortcut_text("Ctrl+Z"))
                    .clicked()
                {
                    self.undo_last();
                    ui.close_menu();
                }
                ui.separator();
                if ui.add(egui::Button::new("Copy full path").shortcut_text("Ctrl+C")).clicked() {
                    ctx.copy_text(self.selected_paths().join("\r\n"));
                    ui.close_menu();
                }
                if ui.add(egui::Button::new("Copy name").shortcut_text("Ctrl+Shift+C")).clicked() {
                    let names: Vec<String> = self.selected_ids().into_iter().map(|id| self.entry_text(id, 1)).collect();
                    ctx.copy_text(names.join("\r\n"));
                    ui.close_menu();
                }
                if ui.add(egui::Button::new("Copy folder path").shortcut_text("Ctrl+Alt+C")).clicked() {
                    let mut dirs: Vec<String> = self.selected_ids().into_iter().map(|id| self.entry_text(id, 2)).collect();
                    dirs.dedup();
                    ctx.copy_text(dirs.join("\r\n"));
                    ui.close_menu();
                }
                if ui.add(egui::Button::new("Select all").shortcut_text("Ctrl+A")).clicked() {
                    self.selected = self.ids.iter().copied().collect();
                    ui.close_menu();
                }
                ui.separator();
                let first = self.first_selected();
                if ui.add_enabled(first.is_some(), egui::Button::new("Rename\u{2026}").shortcut_text("F2")).clicked() {
                    if let Some(id) = first {
                        self.start_rename(id);
                    }
                    ui.close_menu();
                }
                if ui.add_enabled(first.is_some(), egui::Button::new("Delete").shortcut_text("Del")).clicked() {
                    if let Some(id) = first {
                        self.start_delete(id);
                    }
                    ui.close_menu();
                }
                if ui.add_enabled(first.is_some(), egui::Button::new("Show in folder").shortcut_text("Ctrl+Enter")).clicked() {
                    if let Some(id) = first {
                        crate::platform::open_path(&self.entry_text(id, 0));
                    }
                    ui.close_menu();
                }
                if ui.add_enabled(first.is_some(), egui::Button::new("Open as administrator").shortcut_text("Ctrl+Shift+Enter")).clicked() {
                    if let Some(id) = first {
                        crate::platform::open_as_admin(&self.entry_text(id, 0));
                    }
                    ui.close_menu();
                }
                if ui.add_enabled(first.is_some(), egui::Button::new("Properties").shortcut_text("Alt+Enter")).clicked() {
                    if let Some(id) = first {
                        crate::actions::properties(&self.entry_text(id, 0));
                    }
                    ui.close_menu();
                }
            });
            ui.menu_button("View", |ui| {
                crate::widgets::menu_rows(ui);
                let mut ch = false;
                ch |= toggle(ui, &mut self.settings.preview, "Preview pane", "");
                if toggle(ui, &mut self.settings.dark, "Dark theme", "") {
                    self.settings.follow_system = false;
                    theme::apply(ctx, self.settings.dark, &self.settings.accent);
                    ch = true;
                }
                if toggle(ui, &mut self.settings.follow_system, "Theme follows Windows", "") {
                    ch = true;
                }
                ui.menu_button(format!("Zoom ({:.0}%)", ctx.zoom_factor() * 100.0), |ui| {
                    crate::widgets::menu_rows(ui);
                    if ui.add(egui::Button::new("Zoom in").shortcut_text("Ctrl++")).clicked() {
                        egui::gui_zoom::zoom_in(ctx);
                    }
                    if ui.add(egui::Button::new("Zoom out").shortcut_text("Ctrl+-")).clicked() {
                        egui::gui_zoom::zoom_out(ctx);
                    }
                    if ui.add(egui::Button::new("Actual size").shortcut_text("Ctrl+0")).clicked() {
                        ctx.set_zoom_factor(1.0);
                        ui.close_menu();
                    }
                });
                if ui.add(egui::Button::new("Command palette").shortcut_text("Ctrl+K")).clicked() {
                    self.show_palette = true;
                    self.palette_query.clear();
                    ui.close_menu();
                }
                if ui.button("Fit columns to results").on_hover_text("Also: double-click the Name or Location header").clicked() {
                    self.ext.table_gen += 1;
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Quick views", |ui| {
                    crate::widgets::menu_rows(ui);
                    for (i, label) in
                        ["Biggest files", "Biggest folders", "Duplicate names", "Empty folders", "Changed today"].iter().enumerate()
                    {
                        if ui.button(*label).clicked() {
                            self.quick_view(i as u8);
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                ui.menu_button("Accent", |ui| {
                    crate::widgets::menu_rows(ui);
                    for (id, label, _) in theme::ACCENTS.iter() {
                        if ui.radio(self.settings.accent == *id, *label).clicked() {
                            self.settings.accent = id.to_string();
                            theme::apply(ctx, self.settings.dark, id);
                            ch = true;
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                ch |= toggle(ui, &mut self.columns.path, "Path", "");
                ch |= toggle(ui, &mut self.columns.size, "Size", "");
                ch |= toggle(ui, &mut self.columns.extension, "Extension", "");
                ch |= toggle(ui, &mut self.columns.modified, "Date modified", "");
                ch |= toggle(ui, &mut self.columns.created, "Date created", "");
                ch |= toggle(ui, &mut self.columns.attributes, "Attributes", "");
                ui.separator();
                ch |= toggle(ui, &mut self.status_bar, "Status bar", "");
                if ch {
                    self.save_settings();
                }
            });
            ui.menu_button("Search", |ui| {
                crate::widgets::menu_rows(ui);
                let mut ch = false;
                ch |= toggle(ui, &mut self.opts.case, "Match case", "Ctrl+I");
                ch |= toggle(ui, &mut self.opts.whole_word, "Match whole words", "Ctrl+B");
                ch |= toggle(ui, &mut self.opts.path, "Match path", "Ctrl+U");
                ch |= toggle(ui, &mut self.opts.diacritics, "Match diacritics", "Ctrl+M");
                ui.separator();
                ch |= toggle(ui, &mut self.opts.regex, "Enable regex", "Ctrl+R");
                ch |= managed_toggle(ui, &mut self.settings.content_search, "Search file contents", "DisableContentSearch");
                if ui.add(egui::Button::new("New tab").shortcut_text("Ctrl+T")).clicked() {
                    self.new_tab();
                    ui.close_menu();
                }
                ui.separator();
                for (i, (name, _)) in FILTERS.iter().enumerate() {
                    if ui.radio(self.filter == i, *name).clicked() {
                        self.filter = i;
                        ui.close_menu();
                    }
                }
                if ch {
                    self.save_settings();
                }
            });
            let fname = FILTERS[self.filter].0;
            let (open, note) = bookmarks::menu(ui, &mut self.bookmarks, &self.query, self.filter, fname);
            if let Some(n) = note {
                self.message = Some((n, std::time::Instant::now()));
            }
            if let Some(b) = open {
                self.query = b.query;
                self.filter = b.filter;
                self.focus_search = true;
            }
            ui.menu_button("History", |ui| {
                crate::widgets::menu_rows(ui);
                let mut picked = None;
                if self.settings.history.effective() == crate::history::Mode::Off {
                    ui.label("History is turned off (Tools > Options > General)");
                } else if self.history.is_empty() {
                    ui.label("No searches yet");
                }
                for h in self.history.iter().take(15) {
                    let short: String = h.chars().take(48).collect();
                    if ui.button(short).clicked() {
                        picked = Some(h.clone());
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Clear history").clicked() {
                    self.history.clear();
                    crate::history::save(&self.history);
                    crate::frecency::clear();
                    ui.close_menu();
                }
                if let Some(h) = picked {
                    self.query = h;
                    self.focus_search = true;
                }
            });
            ui.menu_button("Tools", |ui| {
                crate::widgets::menu_rows(ui);
                if ui.button("Options\u{2026}").clicked() {
                    self.show_options = true;
                    ui.close_menu();
                }
                self.index_menu(ui, ctx);
                if ui.button("Run as administrator\u{2026}").clicked() {
                    if crate::sysinfo::run_as_admin() {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.close_menu();
                }
                ui.separator();
                let mut ch = false;
                if managed_toggle(ui, &mut self.start_with_windows, "Start with Windows", "StartWithWindows") {
                    crate::sysinfo::set_startup(self.start_with_windows);
                }
                ch |= toggle(ui, &mut self.settings.background, "Close to tray", "");
                let label = format!("Global hotkey ({})", self.settings.hotkey_keys);
                if managed_toggle(ui, &mut self.settings.hotkey, &label, "Hotkey") {
                    self.settings.apply_hotkey();
                    ch = true;
                }
                if ch {
                    self.save_settings();
                }
            });
            ui.menu_button("Help", |ui| {
                crate::widgets::menu_rows(ui);
                if ui.add(egui::Button::new("Search syntax").shortcut_text("F1")).clicked() {
                    self.show_help = true;
                    ui.close_menu();
                }
                if ui.button("Welcome page").clicked() {
                    self.ext.welcome = true;
                    ui.close_menu();
                }
                if ui.button("Open logs folder").on_hover_text("Logs and crash reports, for your support team").clicked() {
                    crate::applog::open_dir();
                    ui.close_menu();
                }
                if ui.button("Check for updates\u{2026}").clicked() {
                    self.check_for_updates();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(format!("About {APP_NAME}")).clicked() {
                    self.show_about = true;
                    ui.close_menu();
                }
            });
        });
    }

    pub(super) fn export(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_file_name("results.efu").add_filter("File List", &["efu", "csv"]).save_file() else {
            return;
        };
        let idx = self.index.read();
        let mut out = String::from("Filename,Size,Date Modified,Date Created,Attributes\r\n");
        for &i in &self.ids {
            let Some(e) = idx.entries.get(i as usize) else { continue };
            let size = if e.is_dir() { String::new() } else { e.size.to_string() };
            out.push_str(&format!("\"{}\",{},{},{},{}\r\n", idx.full_path(e).replace('"', "\"\""), size, e.mtime(), e.ctime(), e.attrs));
        }
        let msg = match std::fs::write(&path, out) {
            Ok(_) => format!("Exported {} results", thousands(self.ids.len() as u64)),
            Err(e) => format!("Export failed: {e}"),
        };
        self.message = Some((msg, Instant::now()));
    }
}

/// A menu toggle that policy may lock: then it shows its value, greyed, with a note.
fn managed_toggle(ui: &mut egui::Ui, v: &mut bool, label: &str, policy: &str) -> bool {
    if crate::policy::is_set(policy) {
        ui.add_enabled_ui(false, |ui| crate::widgets::check_item(ui, *v, label, ""))
            .inner
            .on_disabled_hover_text(crate::policy::note(policy));
        return false;
    }
    toggle(ui, v, label, "")
}

/// A checkable menu entry. Returns true when it was flipped.
fn toggle(ui: &mut egui::Ui, v: &mut bool, label: &str, shortcut: &str) -> bool {
    if crate::widgets::check_item(ui, *v, label, shortcut).clicked() {
        *v = !*v;
        ui.close_menu();
        return true;
    }
    false
}
