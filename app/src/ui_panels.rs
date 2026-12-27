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
        crate::widgets::modal_backdrop(ctx, &pal, "welcome-modal");
        egui::Window::new("Welcome to QuickFind")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new("Find any file or folder by name as you type.").font(theme::semibold(16.0)));
                ui.add_space(4.0);
                let status = if indexed == 0 {
                    "QuickFind is reading your drives now. You can search straight away; results fill in as it goes.".to_string()
                } else {
                    format!("{} files and folders are ready to search.", crate::platform::thousands(indexed))
                };
                ui.label(RichText::new(status).color(pal.dim));
                ui.add_space(10.0);
                ui.label(RichText::new("Try one of these").font(theme::semibold(13.0)));
                ui.horizontal_wrapped(|ui| {
                    for &(q, tip) in crate::help::EXAMPLES {
                        if ui.button(RichText::new(q).font(theme::mono(12.5))).on_hover_text(tip).clicked() {
                            try_query = Some(q);
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("Handy keys").font(theme::semibold(13.0)));
                let hotkey = if self.settings.hotkey {
                    format!("{} brings QuickFind up from anywhere", self.settings.hotkey_keys)
                } else {
                    "A hotkey can bring QuickFind up from anywhere; turn it on in Options".to_string()
                };
                for line in [
                    hotkey,
                    "Enter opens, Ctrl+Enter shows it in its folder, Ctrl+C copies the path".to_string(),
                    "Ctrl+D saves the search; Ctrl+1 to Ctrl+9 open saved searches".to_string(),
                    "F1 lists every search word and key".to_string(),
                ] {
                    ui.label(RichText::new(line).size(12.5));
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Your index, history and settings stay on this PC. The only network request is the update check, which you can turn off. Usage counts are off unless you turn them on.")
                        .size(12.0)
                        .color(pal.dim),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if crate::widgets::primary(ui, &pal, "Start searching", None).clicked() {
                        close = true;
                    }
                    if crate::widgets::action(ui, &pal, "Options\u{2026}", None).clicked() {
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
        let mut f = OptFlags::default();
        crate::widgets::modal_backdrop(ctx, &pal, "options-modal");
        egui::Window::new("Options")
            .order(egui::Order::Foreground)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([760.0, 560.0])
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.opt_find)
                            .hint_text("Search settings")
                            .desired_width(240.0)
                            .margin(egui::Margin::symmetric(8, 6))
                            .id(egui::Id::new("options-find")),
                    );
                    if !self.opt_find.is_empty() && ui.small_button("Clear").clicked() {
                        self.opt_find.clear();
                    }
                });
                if crate::policy::any_set() {
                    egui::Frame::new().fill(pal.accent_soft).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(theme::icon("\u{E72E}")).font(theme::icons(12.0)).color(pal.accent_ink));
                            ui.label(RichText::new("Some settings are managed by your organization.").size(12.5).color(pal.accent_ink));
                            if ui.small_button("Reload").on_hover_text("Read the policy again").clicked() {
                                crate::policy::reload();
                                self.settings = crate::settings::Settings::load();
                                self.settings.apply_rules();
                                self.settings.apply_hotkey();
                            }
                        });
                    });
                }
                ui.separator();
                let find = self.opt_find.trim().to_lowercase();
                ui.horizontal_top(|ui| {
                    if find.is_empty() {
                        ui.vertical(|ui| {
                            ui.set_width(150.0);
                            for (i, (name, _)) in OPTION_PAGES.iter().enumerate() {
                                super::side::nav_row(ui, &pal, "", name, "", Some(self.opt_tab == i as u8))
                                    .clicked()
                                    .then(|| self.opt_tab = i as u8);
                            }
                        });
                        ui.add_space(14.0);
                    }
                    let page = egui::Layout::top_down(egui::Align::Min);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.with_layout(page, |ui| {
                            crate::widgets::form(ui, &pal);
                            if find.is_empty() {
                                self.options_page(ui, self.opt_tab as usize, pal, &mut f);
                                return;
                            }
                            let hits: Vec<usize> = OPTION_PAGES
                                .iter()
                                .enumerate()
                                .filter(|(_, (name, words))| name.to_lowercase().contains(&find) || words.contains(&find))
                                .map(|(i, _)| i)
                                .collect();
                            if hits.is_empty() {
                                ui.label(RichText::new("No setting matches that.").color(pal.dim));
                            }
                            for i in hits {
                                ui.label(RichText::new(OPTION_PAGES[i].0).font(theme::semibold(16.0)));
                                ui.add_space(4.0);
                                self.options_page(ui, i, pal, &mut f);
                                ui.add_space(10.0);
                                ui.separator();
                            }
                        })
                    });
                });
            });
        self.show_options = open;
        if f.check_now {
            self.check_for_updates();
        }
        if f.changed || f.rules_changed {
            theme::apply(ctx, self.settings.dark, &self.settings.accent);
            crate::locale::set_date_override(&self.settings.date_format);
            self.settings.apply_rules();
            self.save_settings();
        }
        if f.rebuild_now {
            self.settings.apply_rules();
            self.save_settings();
            rebuild(self.index.clone(), self.progress.clone(), ctx.clone());
            self.message = Some(("Rebuilding the index...".into(), Instant::now()));
        }
    }

    /// One page of Options.
    fn options_page(&mut self, ui: &mut egui::Ui, page: usize, pal: theme::Pal, f: &mut OptFlags) {
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).size(12.0).color(pal.dim));
        };
        match page {
            0 => {
                ui.label(RichText::new("Appearance").font(theme::semibold(13.0)));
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
                        f.changed = true;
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
                    f.changed |= ui.radio_value(&mut self.settings.compact, false, "Comfortable rows").changed();
                    f.changed |= ui.radio_value(&mut self.settings.compact, true, "Compact rows").changed();
                });
                f.changed |= ui.checkbox(&mut self.settings.preview, "Show preview pane").changed();
                f.changed |= ui.checkbox(&mut self.status_bar, "Show status bar").changed();
                ui.add_space(8.0);
                ui.label(RichText::new("Window").font(theme::semibold(13.0)));
                f.changed |=
                    ui.checkbox(&mut self.settings.background, "Closing the window minimizes it (the hotkey brings it back)").changed();
            }
            1 => {
                ui.label(RichText::new("Search defaults").font(theme::semibold(13.0)));
                let o = &mut self.opts;
                f.changed |= ui.checkbox(&mut o.case, "Match case").changed();
                f.changed |= ui.checkbox(&mut o.whole_word, "Match whole words").changed();
                f.changed |= ui.checkbox(&mut o.path, "Match path").changed();
                f.changed |= ui.checkbox(&mut o.diacritics, "Match accents").changed();
                f.changed |= ui.checkbox(&mut o.regex, "Enable regex").changed();
                ui.add_space(8.0);
                ui.label(RichText::new("While typing").font(theme::semibold(13.0)));
                f.changed |= ui.checkbox(&mut self.settings.suggest, "Suggest earlier searches (Tab accepts)").changed();
                f.changed |= ui.checkbox(&mut self.settings.content_search, "Also search inside files (slower)").changed();
                ui.add_space(8.0);
                ui.label(RichText::new("Read ahead of time").font(theme::semibold(13.0)));
                if crate::policy::content_search_off() {
                    note(ui, &crate::policy::note("DisableContentSearch"));
                } else {
                    note(
                        ui,
                        "QuickFind reads the text of files in these folders in the background, including Word, Excel, \
                         PowerPoint and (with the Windows text filters) PDF, so content: finds them at once.",
                    );
                    let mut remove = None;
                    for (i, folder) in self.settings.content_folders.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(folder);
                            if ui.small_button("Remove").on_hover_text(format!("Stop reading {folder}")).clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    let mut list_changed = false;
                    if let Some(i) = remove {
                        self.settings.content_folders.remove(i);
                        list_changed = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Add a folder\u{2026}").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let d = dir.to_string_lossy().into_owned();
                                if !self.settings.content_folders.iter().any(|x| x.eq_ignore_ascii_case(&d)) {
                                    self.settings.content_folders.push(d);
                                    list_changed = true;
                                }
                            }
                        }
                        let files = crate::content::FILES.load(std::sync::atomic::Ordering::Relaxed);
                        let state = if crate::content::RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
                            format!("Reading\u{2026} {} files so far", crate::platform::thousands(files as u64))
                        } else if files > 0 {
                            format!("{} files read", crate::platform::thousands(files as u64))
                        } else {
                            String::new()
                        };
                        ui.label(RichText::new(state).color(pal.dim));
                    });
                    if list_changed {
                        crate::content::set_folders(&self.settings.content_folders);
                        f.changed = true;
                    }
                }
            }
            2 => {
                ui.label(RichText::new("Drives to index").font(theme::semibold(13.0)));
                let extra_locked = crate::policy::is_set("IncludeRemovable");
                let r =
                    ui.add_enabled(!extra_locked, egui::Checkbox::new(&mut self.settings.include_extra, "Include USB and network drives"));
                if r.changed() {
                    f.rules_changed = true;
                }
                if extra_locked {
                    r.on_disabled_hover_text(crate::policy::note("IncludeRemovable"));
                }
                let forced_off = crate::policy::drives_off();
                for d in scan::fixed_drives() {
                    if forced_off.iter().any(|x| x.eq_ignore_ascii_case(&d)) {
                        ui.add_enabled(false, egui::Checkbox::new(&mut false, &d)).on_disabled_hover_text(crate::policy::note("DrivesOff"));
                        continue;
                    }
                    let mut on = !self.settings.drives_off.iter().any(|x| x.eq_ignore_ascii_case(&d));
                    if ui.checkbox(&mut on, &d).changed() {
                        self.settings.drives_off.retain(|x| !x.eq_ignore_ascii_case(&d));
                        if !on {
                            self.settings.drives_off.push(d.clone());
                        }
                        f.rules_changed = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Excluded folders").font(theme::semibold(13.0)));
                note(ui, "One per line: a folder name such as node_modules, or a full path.");
                let forced = crate::policy::exclude_folders();
                if !forced.is_empty() {
                    ui.label(
                        RichText::new(format!("Always left out by your organization: {}", forced.join(", "))).size(12.0).color(pal.dim),
                    )
                    .on_hover_text(crate::policy::note("ExcludeFolders"));
                }
                f.rules_changed |=
                    ui.add(egui::TextEdit::multiline(&mut self.settings.exclude).desired_rows(5).desired_width(f32::INFINITY)).changed();
                f.rules_changed |= ui.checkbox(&mut self.settings.hide_hidden, "Leave out hidden files and folders").changed();
                f.rules_changed |= ui.checkbox(&mut self.settings.hide_system, "Leave out system files and folders").changed();
                f.rules_changed |= ui.checkbox(&mut self.settings.junk, "Leave out system junk (Temp, Recycle Bin, ~$ files)").changed();
                ui.add_space(8.0);
                if ui.button("Apply and rebuild index").clicked() {
                    f.rebuild_now = true;
                }
                note(ui, "Changes here take effect when the index is rebuilt.");
            }
            3 => {
                let c = &mut self.columns;
                ui.label(RichText::new("Show columns").font(theme::semibold(13.0)));
                f.changed |= ui.checkbox(&mut c.path, "Path").changed();
                f.changed |= ui.checkbox(&mut c.size, "Size").changed();
                f.changed |= ui.checkbox(&mut c.extension, "Extension").changed();
                f.changed |= ui.checkbox(&mut c.modified, "Date Modified").changed();
                f.changed |= ui.checkbox(&mut c.created, "Date Created").changed();
                f.changed |= ui.checkbox(&mut c.attributes, "Attributes").changed();
            }
            4 => {
                ui.label(RichText::new("Global hotkey").font(theme::semibold(13.0)));
                f.changed |= self.hotkey_options(ui, pal);
                ui.add_space(8.0);
                ui.label(RichText::new("Keys in the window").font(theme::semibold(13.0)));
                egui::Grid::new("shortcut-list").num_columns(2).spacing([16.0, 4.0]).striped(true).show(ui, |ui| {
                    for (keys, what) in SHORTCUTS {
                        ui.label(RichText::new(*keys).monospace());
                        ui.label(*what);
                        ui.end_row();
                    }
                });
            }
            5 => {
                ui.label(RichText::new("Search history").font(theme::semibold(13.0)));
                f.changed |= self.history_options(ui, pal);
                ui.add_space(8.0);
                ui.label(RichText::new("What stays on this PC").font(theme::semibold(13.0)));
                note(
                    ui,
                    "The index, your settings, saved searches and history are kept in your profile on this PC. \
                     QuickFind sends nothing about your files anywhere.",
                );
                if ui.button("Open the data folder").clicked() {
                    if let Some(dir) = crate::index::cache_path().parent() {
                        crate::platform::open(&dir.to_string_lossy());
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Help improve QuickFind").font(theme::semibold(13.0)));
                let can = crate::telemetry::available();
                ui.add_enabled_ui(can, |ui| {
                    let a = ui.checkbox(&mut self.settings.telemetry, "Send a daily count of how features are used");
                    let b = ui.checkbox(&mut self.settings.crash_upload, "Send crash reports");
                    if a.changed() || b.changed() {
                        crate::telemetry::set(self.settings.telemetry, self.settings.crash_upload);
                        f.changed = true;
                    }
                });
                let why = if crate::policy::is_set("DisableTelemetry") {
                    "Your organisation has turned these off."
                } else if !can {
                    "This copy of QuickFind has no address to send to, so nothing is sent."
                } else {
                    "Both are off unless you turn them on. Counts hold no file names, searches or paths, \
                     and crash reports have every path removed."
                };
                note(ui, why);
                egui::CollapsingHeader::new("Show what is sent").show(ui, |ui| {
                    let mut text = crate::telemetry::usage_json();
                    ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_rows(4).interactive(false));
                });
            }
            6 => {
                ui.label(RichText::new("Updates").font(theme::semibold(13.0)));
                let updates_off = crate::policy::is_set("DisableUpdates");
                ui.horizontal(|ui| {
                    let r = ui.add_enabled_ui(!updates_off, |ui| {
                        if ui.checkbox(&mut self.settings.update_check, "Check for updates automatically").changed() {
                            crate::update::Updater::set_auto(self.settings.update_check);
                            f.changed = true;
                        }
                        if ui.button("Check now").clicked() {
                            f.check_now = true;
                        }
                    });
                    if updates_off {
                        r.response.on_disabled_hover_text(crate::policy::note("DisableUpdates"));
                    }
                });
                note(
                    ui,
                    &format!(
                        "Version {}. Only the latest release number is requested; nothing about you or your files is sent.",
                        crate::update::CURRENT
                    ),
                );
            }
            _ => {
                ui.label(RichText::new("Date format").font(theme::semibold(13.0)));
                note(ui, "A pattern such as %Y-%m-%d %H:%M. Leave it empty to follow the Windows regional format.");
                f.changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.date_format).desired_width(220.0)).changed();
                ui.add_space(8.0);
                ui.label(RichText::new("Custom actions").font(theme::semibold(13.0)));
                if crate::policy::is_set("DisableCustomActions") {
                    note(ui, &crate::policy::note("DisableCustomActions"));
                } else {
                    note(
                        ui,
                        "One per line: a name, a bar, then the program to run, such as \
                         Open in VS Code | code {path}. {path}, {folder}, {name} and {ext} are filled in for each selected file. \
                         They show in the right-click menu and the command palette.",
                    );
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut self.actions_text)
                            .code_editor()
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("Open in VS Code | code {path}"),
                    );
                    if r.changed() {
                        self.settings.actions = self
                            .actions_text
                            .lines()
                            .filter(|l| crate::custom::parse_line(l).is_some())
                            .map(|l| l.trim().to_string())
                            .collect();
                        crate::custom::set(&self.settings.actions);
                        f.changed = true;
                    }
                    let bad = self.actions_text.lines().filter(|l| !l.trim().is_empty() && crate::custom::parse_line(l).is_none()).count();
                    if bad > 0 {
                        note(ui, &format!("{bad} line(s) need a name, a bar and a command, and are left out."));
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Copy settings to another PC").font(theme::semibold(13.0)));
                note(ui, "Exports everything on these pages to a text file that QuickFind on another PC can import.");
                ui.horizontal(|ui| {
                    if ui.button("Export settings\u{2026}").clicked() {
                        self.export_settings();
                    }
                    if ui.button("Import settings\u{2026}").clicked() {
                        self.import_settings(ui.ctx());
                    }
                });
            }
        }
    }

    fn export_settings(&mut self) {
        let Some(path) =
            rfd::FileDialog::new().set_file_name("QuickFind settings.txt").add_filter("QuickFind settings", &["txt"]).save_file()
        else {
            return;
        };
        self.save_settings();
        let text = crate::settings::Settings::load_user().export_text();
        let note = match std::fs::write(&path, text) {
            Ok(()) => "Settings exported".to_string(),
            Err(e) => format!("Could not export settings: {e}"),
        };
        self.message = Some((note, Instant::now()));
    }

    fn import_settings(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new().add_filter("QuickFind settings", &["txt"]).pick_file() else { return };
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
        let note = match read.and_then(|t| crate::settings::Settings::import_text(&t, &self.settings)) {
            Ok(user) => {
                user.save();
                self.settings = crate::settings::Settings::load();
                self.opts = self.settings.opts;
                self.columns = self.settings.columns;
                self.status_bar = self.settings.status_bar;
                theme::apply(ctx, self.settings.dark, &self.settings.accent);
                ctx.set_zoom_factor(self.settings.zoom);
                crate::locale::set_date_override(&self.settings.date_format);
                crate::frecency::set_mode(self.settings.history);
                crate::update::Updater::set_auto(self.settings.update_check);
                crate::telemetry::set(self.settings.telemetry, self.settings.crash_upload);
                crate::custom::set(&self.settings.actions);
                crate::content::set_folders(&self.settings.content_folders);
                self.actions_text = self.settings.actions.join("\n");
                self.settings.apply_rules();
                self.settings.apply_hotkey();
                match self.settings.actions.len() {
                    0 => "Settings imported. Indexing changes take effect when the index is rebuilt.".to_string(),
                    n => format!(
                        "Settings imported, with {n} custom action(s). Check what they run in Options \u{2192} Advanced before you use them."
                    ),
                }
            }
            Err(e) => format!("Could not import settings: {e}"),
        };
        self.message = Some((note, Instant::now()));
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
        crate::widgets::modal_backdrop(ctx, &pal, "batch-modal");
        egui::Window::new("Batch Rename")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
        crate::widgets::modal_backdrop(ctx, &theme::get(ctx), "rename-modal");
        egui::Window::new("Rename")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
        crate::widgets::modal_backdrop(ctx, &theme::get(ctx), "delete-modal");
        egui::Window::new("Delete")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
                    if ui
                        .add(egui::Button::new(RichText::new("Delete").color(Color32::WHITE)).fill(Color32::from_rgb(200, 60, 70)))
                        .clicked()
                    {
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

#[derive(Default)]
struct OptFlags {
    changed: bool,
    rules_changed: bool,
    rebuild_now: bool,
    check_now: bool,
}

/// The pages of Options, with the words the settings search matches on each.
const OPTION_PAGES: [(&str, &str); 8] = [
    ("General", "appearance theme dark light zoom rows compact comfortable preview pane status bar window close minimize tray background"),
    ("Search", "match case whole words path accents diacritics regex defaults suggest suggestions typing content inside files read ahead index folders pdf word documents"),
    ("Indexing", "drives usb network removable exclude excluded folders hidden system junk temp recycle rebuild index"),
    ("Columns", "columns path size extension date modified created attributes"),
    ("Shortcuts", "hotkey global keys keyboard shortcuts launcher compact search box ctrl"),
    (
        "Privacy",
        "history searches suggestions opened often frecency data folder profile sends nothing privacy telemetry usage crash reports",
    ),
    ("Updates", "updates check version release automatically"),
    ("Advanced", "date format time pattern export import copy settings another pc backup custom actions command program open in editor"),
];

/// Keys in the main window, for the Shortcuts page.
const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+F", "Go to the search box"),
    ("Enter", "Open the selected file"),
    ("Ctrl+Enter", "Show in folder"),
    ("Ctrl+Shift+Enter", "Run as administrator"),
    ("Ctrl+C", "Copy the full path"),
    ("Ctrl+Shift+C", "Copy the name"),
    ("Ctrl+Alt+C", "Copy the folder"),
    ("Ctrl+I / B / U", "Match case / whole words / path"),
    ("Ctrl+M / R", "Match accents / regex"),
    ("Ctrl+T / Ctrl+W", "New tab / close tab"),
    ("Ctrl+D", "Save this search"),
    ("Ctrl+1 to Ctrl+9", "Open a saved search"),
    ("Ctrl+K", "Command palette"),
    ("Ctrl+Z", "Undo the last rename or move"),
    ("Ctrl+plus / minus / 0", "Zoom in / out / reset"),
];
