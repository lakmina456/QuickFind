//! The Options, Rename, Delete and Batch Rename windows.

use super::App;

use crate::scan;
use crate::startup::rebuild;
use crate::theme;
use eframe::egui::{self, Align2, Color32, RichText};
use std::time::Instant;

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        self.options_window(ctx);
        self.rename_window(ctx);
        self.delete_window(ctx);
        self.batch_window(ctx);
        self.welcome_window(ctx);
    }

    /// First start (and Help > Welcome): what QuickFind does, a few searches to try, where data stays.
    fn welcome_window(&mut self, ctx: &egui::Context) {
        if !self.ext.welcome {
            return;
        }
        let pal = theme::get(ctx);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut options = false;
        let mut try_query: Option<&str> = None;
        let indexed = crate::search::INDEXED.load(std::sync::atomic::Ordering::Relaxed);
        egui::Window::new("Welcome to QuickFind")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new("Find any file or folder by name as you type.").size(16.0).strong());
                ui.add_space(4.0);
                let status = if indexed == 0 {
                    "QuickFind is reading your drives now. You can search straight away; results fill in as it goes.".to_string()
                } else {
                    format!("{} files and folders are ready to search.", crate::platform::thousands(indexed))
                };
                ui.label(RichText::new(status).color(pal.dim));
                ui.add_space(10.0);
                ui.label(RichText::new("Try one of these").strong());
                ui.horizontal_wrapped(|ui| {
                    for &(q, tip) in crate::help::EXAMPLES {
                        if ui.button(RichText::new(q).font(theme::mono(12.5))).on_hover_text(tip).clicked() {
                            try_query = Some(q);
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("Handy keys").strong());
                let hotkey = if self.settings.hotkey { self.settings.hotkey_keys.as_str() } else { "off (turn it on in Options)" };
                for line in [
                    format!("{hotkey}  brings QuickFind up from anywhere"),
                    "Enter opens, Ctrl+Enter shows it in its folder, Ctrl+C copies the path".to_string(),
                    "Ctrl+D saves the search; Ctrl+1 to Ctrl+9 open saved searches".to_string(),
                    "F1 lists every search word and key".to_string(),
                ] {
                    ui.label(RichText::new(line).size(12.5));
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Your index, history and settings stay on this PC. The only network request is the update check, which you can turn off.")
                        .size(12.0)
                        .color(pal.dim),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Start searching").strong()).fill(pal.accent_soft)).clicked() {
                        close = true;
                    }
                    if ui.button("Options\u{2026}").clicked() {
                        options = true;
                    }
                });
            });
        if let Some(q) = try_query {
            self.query = q.to_string();
            close = true;
        }
        if options {
            self.show_options = true;
            close = true;
        }
        if close {
            self.ext.welcome = false;
            self.focus_search = true;
            if !self.settings.welcomed {
                self.settings.welcomed = true;
                self.save_settings();
            }
        }
    }

    fn options_window(&mut self, ctx: &egui::Context) {
        if !self.show_options {
            return;
        }
        let pal = theme::get(ctx);
        let mut open = true;
        let mut changed = false;
        let mut rules_changed = false;
        let mut rebuild_now = false;
        let mut check_now = false;
        egui::Window::new("Options").open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in ["General", "Indexing", "Columns"].iter().enumerate() {
                    ui.selectable_value(&mut self.opt_tab, i as u8, *name);
                }
            });
            ui.separator();
            if crate::policy::any_set() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Some settings are managed by your organization.").size(12.5).color(pal.dim));
                    if ui.small_button("Reload").on_hover_text("Read the policy again").clicked() {
                        crate::policy::reload();
                        self.settings = crate::settings::Settings::load();
                        self.settings.apply_rules();
                        self.settings.apply_hotkey();
                    }
                });
                ui.add_space(4.0);
            }
            match self.opt_tab {
                0 => {
                    ui.label(RichText::new("Appearance").strong());
                    ui.horizontal(|ui| {
                        let mut mode = if self.settings.follow_system { 2 } else { self.settings.dark as u8 };
                        let before = mode;
                        ui.radio_value(&mut mode, 0, "Light");
                        ui.radio_value(&mut mode, 1, "Dark");
                        ui.radio_value(&mut mode, 2, "Same as Windows");
                        if mode != before {
                            self.settings.follow_system = mode == 2;
                            if mode < 2 {
                                self.settings.dark = mode == 1;
                            } else if let Some(t) = ui.ctx().system_theme() {
                                self.settings.dark = t == egui::Theme::Dark;
                            }
                            changed = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(format!("Zoom {:.0}%", ui.ctx().zoom_factor() * 100.0));
                        if ui.small_button("\u{2212}").on_hover_text("Ctrl+minus").clicked() {
                            egui::gui_zoom::zoom_out(ui.ctx());
                        }
                        if ui.small_button("+").on_hover_text("Ctrl+plus").clicked() {
                            egui::gui_zoom::zoom_in(ui.ctx());
                        }
                        if ui.small_button("100%").on_hover_text("Ctrl+0").clicked() {
                            ui.ctx().set_zoom_factor(1.0);
                        }
                    });
                    ui.horizontal(|ui| {
                        changed |= ui.radio_value(&mut self.settings.compact, false, "Comfortable rows").changed();
                        changed |= ui.radio_value(&mut self.settings.compact, true, "Compact rows").changed();
                    });
                    changed |= ui.checkbox(&mut self.settings.preview, "Show preview pane").changed();
                    changed |= ui.checkbox(&mut self.status_bar, "Show status bar").changed();
                    changed |=
                        ui.checkbox(&mut self.settings.background, "Closing the window minimizes it (the hotkey brings it back)").changed();
                    ui.add_space(8.0);
                    ui.label(RichText::new("Global hotkey").strong());
                    changed |= self.hotkey_options(ui, pal);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Search history").strong());
                    changed |= self.history_options(ui, pal);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Updates").strong());
                    let updates_off = crate::policy::is_set("DisableUpdates");
                    ui.horizontal(|ui| {
                        let r = ui.add_enabled_ui(!updates_off, |ui| {
                            if ui.checkbox(&mut self.settings.update_check, "Check for updates automatically").changed() {
                                crate::update::Updater::set_auto(self.settings.update_check);
                                changed = true;
                            }
                            if ui.button("Check now").clicked() {
                                check_now = true;
                            }
                        });
                        if updates_off {
                            r.response.on_disabled_hover_text(crate::policy::note("DisableUpdates"));
                        }
                    });
                    ui.label(
                        RichText::new(format!(
                            "Version {}. Only the latest release number is requested from GitHub; nothing about you or your files is sent.",
                            crate::update::CURRENT
                        ))
                        .size(12.0)
                        .color(pal.dim),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("Search defaults").strong());
                    let o = &mut self.opts;
                    changed |= ui.checkbox(&mut o.case, "Match case").changed();
                    changed |= ui.checkbox(&mut o.whole_word, "Match whole words").changed();
                    changed |= ui.checkbox(&mut o.path, "Match path").changed();
                    changed |= ui.checkbox(&mut o.diacritics, "Match accents").changed();
                    changed |= ui.checkbox(&mut o.regex, "Enable regex").changed();
                }
                1 => {
                    ui.label(RichText::new("Drives to index").strong());
                    let extra_locked = crate::policy::is_set("IncludeRemovable");
                    let r = ui.add_enabled(
                        !extra_locked,
                        egui::Checkbox::new(&mut self.settings.include_extra, "Include USB and network drives"),
                    );
                    if r.changed() {
                        rules_changed = true;
                    }
                    if extra_locked {
                        r.on_disabled_hover_text(crate::policy::note("IncludeRemovable"));
                    }
                    let forced_off = crate::policy::drives_off();
                    for d in scan::fixed_drives() {
                        if forced_off.iter().any(|x| x.eq_ignore_ascii_case(&d)) {
                            ui.add_enabled(false, egui::Checkbox::new(&mut false, &d))
                                .on_disabled_hover_text(crate::policy::note("DrivesOff"));
                            continue;
                        }
                        let mut on = !self.settings.drives_off.iter().any(|x| x.eq_ignore_ascii_case(&d));
                        if ui.checkbox(&mut on, &d).changed() {
                            self.settings.drives_off.retain(|x| !x.eq_ignore_ascii_case(&d));
                            if !on {
                                self.settings.drives_off.push(d.clone());
                            }
                            rules_changed = true;
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Excluded folders").strong());
                    ui.label(RichText::new("One per line: a folder name such as node_modules, or a full path.").size(12.0).color(pal.dim));
                    let forced = crate::policy::exclude_folders();
                    if !forced.is_empty() {
                        ui.label(
                            RichText::new(format!("Always left out by your organization: {}", forced.join(", "))).size(12.0).color(pal.dim),
                        )
                        .on_hover_text(crate::policy::note("ExcludeFolders"));
                    }
                    rules_changed |= ui
                        .add(egui::TextEdit::multiline(&mut self.settings.exclude).desired_rows(5).desired_width(f32::INFINITY))
                        .changed();
                    rules_changed |= ui.checkbox(&mut self.settings.hide_hidden, "Leave out hidden files and folders").changed();
                    rules_changed |= ui.checkbox(&mut self.settings.hide_system, "Leave out system files and folders").changed();
                    ui.add_space(8.0);
                    if ui.button("Apply and rebuild index").clicked() {
                        rebuild_now = true;
                    }
                    ui.label(RichText::new("Changes here take effect when the index is rebuilt.").size(12.0).color(pal.dim));
                }
                _ => {
                    let c = &mut self.columns;
                    ui.label(RichText::new("Show columns").strong());
                    changed |= ui.checkbox(&mut c.path, "Path").changed();
                    changed |= ui.checkbox(&mut c.size, "Size").changed();
                    changed |= ui.checkbox(&mut c.extension, "Extension").changed();
                    changed |= ui.checkbox(&mut c.modified, "Date Modified").changed();
                    changed |= ui.checkbox(&mut c.created, "Date Created").changed();
                    changed |= ui.checkbox(&mut c.attributes, "Attributes").changed();
                }
            }
        });
        self.show_options = open;
        if check_now {
            self.check_for_updates();
        }
        if changed || rules_changed {
            theme::apply(ctx, self.settings.dark, &self.settings.accent);
            self.settings.apply_rules();
            self.save_settings();
        }
        if rebuild_now {
            self.settings.apply_rules();
            self.save_settings();
            rebuild(self.index.clone(), self.progress.clone(), ctx.clone());
            self.message = Some(("Rebuilding the index...".into(), Instant::now()));
        }
    }

    /// The hotkey row in Options: on/off, a "press keys" box, Apply, and whether it works.
    fn history_options(&mut self, ui: &mut egui::Ui, pal: theme::Pal) -> bool {
        use crate::history::Mode;
        let mut changed = false;
        let forced = crate::policy::get_bool("DisableHistory") == Some(true);
        ui.add_enabled_ui(!forced, |ui| {
            let before = self.settings.history;
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.settings.history, Mode::Keep, "Keep between runs");
                ui.radio_value(&mut self.settings.history, Mode::Session, "Forget when QuickFind closes");
                ui.radio_value(&mut self.settings.history, Mode::Off, "Don't keep");
            });
            if self.settings.history != before {
                changed = true;
                crate::frecency::set_mode(self.settings.history);
                match self.settings.history {
                    Mode::Keep => crate::history::save(&self.history),
                    Mode::Session => crate::history::forget_file(),
                    Mode::Off => {
                        self.history.clear();
                        crate::history::forget_file();
                    }
                }
            }
            changed |= ui.checkbox(&mut self.settings.suggest, "Suggest earlier searches while typing (Tab accepts)").changed();
            ui.label(
                RichText::new("Files you open from QuickFind are kept the same way, so the ones you open often come first.")
                    .size(12.0)
                    .color(pal.dim),
            );
        });
        if forced {
            ui.label(RichText::new(crate::policy::note("DisableHistory")).size(12.0).color(pal.dim));
        }
        changed
    }

    fn hotkey_options(&mut self, ui: &mut egui::Ui, pal: theme::Pal) -> bool {
        if crate::policy::is_set("Hotkey") {
            let keys = if self.settings.hotkey { self.settings.hotkey_keys.clone() } else { "turned off".to_string() };
            ui.label(format!("Hotkey: {keys}"));
            ui.label(RichText::new(crate::policy::note("Hotkey")).size(12.0).color(pal.dim));
            return self.launcher_option(ui);
        }
        let changed = self.hotkey_editor(ui, pal);
        changed | self.launcher_option(ui)
    }

    /// Whether the hotkey opens the compact launcher or the full window.
    fn launcher_option(&mut self, ui: &mut egui::Ui) -> bool {
        let r = ui.add_enabled(
            self.settings.hotkey,
            egui::Checkbox::new(&mut self.settings.launcher, "Hotkey opens a compact search box (Tab for the full window)"),
        );
        if r.changed() {
            self.settings.apply_hotkey();
        }
        r.changed()
    }

    fn hotkey_editor(&mut self, ui: &mut egui::Ui, pal: theme::Pal) -> bool {
        let mut changed = false;
        if self.ext.hotkey_edit.is_empty() {
            self.ext.hotkey_edit = self.settings.hotkey_keys.clone();
        }
        if ui.checkbox(&mut self.settings.hotkey, "Show QuickFind from anywhere with a hotkey").changed() {
            self.settings.apply_hotkey();
            changed = true;
        }
        ui.horizontal(|ui| {
            if self.ext.hotkey_recording {
                let pressed = ui.ctx().input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*modifiers, *key)),
                        _ => None,
                    })
                });
                if let Some((m, k)) = pressed {
                    if k == egui::Key::Escape {
                        self.ext.hotkey_recording = false;
                    } else if let Some(text) = crate::hotkey::from_egui(m, k) {
                        self.ext.hotkey_edit = text;
                        self.ext.hotkey_recording = false;
                    }
                }
                ui.label(RichText::new("Press the keys\u{2026}  (Esc cancels)").color(pal.accent));
                ui.ctx().request_repaint();
            } else {
                ui.add(egui::TextEdit::singleline(&mut self.ext.hotkey_edit).desired_width(170.0));
                if ui.button("Record").on_hover_text("Press the keys you want").clicked() {
                    self.ext.hotkey_recording = true;
                }
            }
            let differs = self.ext.hotkey_edit.trim() != self.settings.hotkey_keys;
            if ui.add_enabled(differs && !self.ext.hotkey_recording, egui::Button::new("Apply")).clicked() {
                match crate::hotkey::parse(&self.ext.hotkey_edit) {
                    Ok(_) => {
                        self.settings.hotkey_keys = self.ext.hotkey_edit.trim().to_string();
                        self.settings.hotkey = true;
                        self.settings.apply_hotkey();
                        self.ext.hotkey_error = None;
                        changed = true;
                    }
                    Err(e) => self.ext.hotkey_error = Some(e),
                }
            }
        });
        let (_, status) = crate::tray::hotkey_status();
        let (text, color) = match (&self.ext.hotkey_error, status) {
            (Some(e), _) => (e.clone(), Color32::from_rgb(200, 60, 70)),
            (None, Some(Err(e))) => (e, Color32::from_rgb(200, 60, 70)),
            (None, Some(Ok(label))) => (format!("{label} is working."), pal.dim),
            (None, None) if self.settings.hotkey => ("The hotkey works only on Windows for now.".to_string(), pal.dim),
            (None, None) => ("The hotkey is off.".to_string(), pal.dim),
        };
        ui.label(RichText::new(text).size(12.0).color(color));
        changed
    }

    fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.batch.take() else { return };
        let names: Vec<String> = b
            .paths
            .iter()
            .map(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
            .collect();
        let (mut apply, mut cancel) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        let pal = theme::get(ctx);
        egui::Window::new("Batch Rename").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("{} item(s)", names.len()));
            egui::Grid::new("batch").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Find");
                ui.add(egui::TextEdit::singleline(&mut b.find).desired_width(260.0));
                ui.end_row();
                ui.label("Replace with");
                ui.add(egui::TextEdit::singleline(&mut b.with).desired_width(260.0));
                ui.end_row();
            });
            ui.checkbox(&mut b.number, "Add a number (1, 2, 3 ...) before the extension");
            ui.add_space(4.0);
            ui.label(RichText::new("Preview").size(12.0).color(pal.dim));
            let new = crate::actions::batch_names(&names, &b.find, &b.with, b.number);
            for (o, n) in names.iter().zip(&new).take(5) {
                ui.label(RichText::new(format!("{o}  ->  {n}")).size(12.0));
            }
            if names.len() > 5 {
                ui.label(RichText::new(format!("... and {} more", names.len() - 5)).size(12.0).color(pal.dim));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                apply = ui.button("Rename all").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if apply {
            let new = crate::actions::batch_names(&names, &b.find, &b.with, b.number);
            let msg = crate::actions::batch_rename(&b.paths, &new);
            self.message = Some((msg, Instant::now()));
        } else if !cancel {
            self.batch = Some(b);
        }
    }

    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((id, mut text)) = self.rename.take() else { return };
        let (mut ok, mut cancel) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        egui::Window::new("Rename").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(340.0));
            if r.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            } else if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ok |= ui.button("Rename").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if ok {
            let msg = match crate::actions::rename(&self.entry_text(id, 0), &text) {
                Ok(()) => "Renamed".to_string(),
                Err(e) => e,
            };
            self.message = Some((msg, Instant::now()));
        } else if !cancel {
            self.rename = Some((id, text));
        }
    }

    fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(paths) = self.confirm_delete.take() else { return };
        let (mut yes, mut cancel) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        egui::Window::new("Delete").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("Move {} item(s) to the Recycle Bin?", paths.len()));
            ui.add_space(4.0);
            for p in paths.iter().take(5) {
                ui.label(RichText::new(p).size(12.0).color(theme::get(ctx).dim));
            }
            if paths.len() > 5 {
                ui.label(format!("... and {} more", paths.len() - 5));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Delete").color(Color32::WHITE)).fill(Color32::from_rgb(200, 60, 70))).clicked() {
                    yes = true;
                }
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if yes {
            let msg = match crate::actions::recycle(&paths) {
                Ok(()) => format!("Moved {} item(s) to the Recycle Bin", paths.len()),
                Err(e) => e,
            };
            self.message = Some((msg, Instant::now()));
            self.selected.clear();
        } else if !cancel {
            self.confirm_delete = Some(paths);
        }
    }
}
