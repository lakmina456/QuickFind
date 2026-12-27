//! The main window: state, search, selection, keyboard and the frame layout.

use crate::bookmarks::{self, Bookmark};
use crate::filters::FILTERS;
use crate::index::Index;
use crate::platform::open_path;
use crate::preview::{self, Body, Preview};
use crate::query::Options;
use crate::scan::Progress;
use crate::search::{self, Reply, Request, SortKey};
use crate::settings::Settings;
use crate::startup::{setup_style, start_indexing};
use crate::table::{Columns, RowAction};
use crate::theme;
use eframe::egui::{self, Key};
use parking_lot::RwLock;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const APP_NAME: &str = "QuickFind";

#[path = "ui_start.rs"]
mod start;
pub use start::StartOptions;
#[path = "ui_bar.rs"]
mod bar;
#[path = "ui_inspector.rs"]
mod inspector;
#[path = "ui_launcher.rs"]
mod launcher;
#[path = "ui_layout.rs"]
mod layout_impl;
#[path = "ui_menus.rs"]
mod menus;
#[path = "ui_panels.rs"]
mod panels;
#[path = "ui_side.rs"]
mod side;
#[path = "ui_update.rs"]
mod update_ui;

pub struct App {
    index: Arc<RwLock<Index>>,
    progress: Arc<Progress>,
    req_tx: Sender<Request>,
    rep_rx: Receiver<Reply>,
    query: String,
    opts: Options,
    filter: usize,
    sort: SortKey,
    ascending: bool,
    ids: Vec<u32>,
    ids_epoch: u64,
    error: Option<String>,
    millis: u128,
    serial: u64,
    shown_serial: u64,
    last_req: Option<Request>,
    last_sent: Instant,
    selected: HashSet<u32>,
    anchor: Option<usize>,
    cursor: Option<usize>,
    results_focus: bool,
    scroll_to: Option<usize>,
    columns: Columns,
    status_bar: bool,
    show_help: bool,
    show_about: bool,
    show_options: bool,
    opt_tab: u8,
    opt_find: String,
    /// The custom actions box in Options, one "Name | command" per line.
    actions_text: String,
    focus_search: bool,
    title: String,
    screenshot: Option<PathBuf>,
    frame: u32,
    shot_sent: bool,
    bookmarks: Vec<Bookmark>,
    message: Option<(String, Instant)>,
    settings: Settings,
    preview: Option<Preview>,
    preview_for: Option<u32>,
    rename: Option<(u32, String)>,
    confirm_delete: Option<Vec<String>>,
    icons: std::cell::RefCell<crate::icons::IconCache>,
    size_f: usize,
    date_f: usize,
    history: Vec<String>,
    /// The results include close spellings.
    fuzzy: bool,
    /// The compact launcher opened by the hotkey.
    launch: launcher::Launcher,
    /// A Windows preview handler showing the selected document, and where this frame wants it.
    shell_host: Option<crate::shell_preview::Host>,
    shell_rect: std::cell::Cell<Option<egui::Rect>>,
    task_tx: Sender<String>,
    task_rx: Receiver<String>,
    tabs: Vec<Tab>,
    tab: usize,
    batch: Option<Batch>,
    quitting: bool,
    location: Option<String>,
    show_palette: bool,
    palette_query: String,
    palette_idx: usize,
    drive_labels: Vec<(String, String)>,
    start_with_windows: bool,
    copied_path: bool,
    prev_total: u64,
    theme_dirty: bool,
    auto_select: bool,
    updater: crate::update::Updater,
    show_update: bool,
    /// After the user clicks Update, download and install without another prompt.
    update_apply: bool,
    /// State added for the enterprise plan, grouped so new features don't
    /// have to touch the long constructor above.
    ext: Extras,
}

#[derive(Default)]
pub struct Extras {
    /// Options > General: the hotkey being edited, and whether the next key press is captured.
    hotkey_edit: String,
    hotkey_recording: bool,
    hotkey_error: Option<String>,
    /// Last hotkey status shown, so each clash is announced once.
    hotkey_seen: u64,
    /// Results table layout generation; bumping it fits the columns to the results again.
    pub table_gen: u64,
    /// Whether the pointer was on the search box's suggestion list last frame (keeps it open for a click).
    pub suggest_hover: bool,
    /// The welcome page is showing.
    pub welcome: bool,
}

/// One search tab: everything that makes up a search.
#[derive(Clone)]
pub struct Tab {
    query: String,
    filter: usize,
    size_f: usize,
    date_f: usize,
    sort: SortKey,
    ascending: bool,
}

impl Default for Tab {
    fn default() -> Self {
        Tab { query: String::new(), filter: 0, size_f: 0, date_f: 0, sort: SortKey::Name, ascending: true }
    }
}

/// The batch-rename window's state.
pub struct Batch {
    paths: Vec<String>,
    find: String,
    with: String,
    number: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, start: StartOptions) -> Self {
        let mut app = Self::create(cc, screenshot);
        if crate::applog::take_crash_notice().is_some() {
            app.message =
                Some(("QuickFind closed unexpectedly last time. A crash report is in Help > Open logs folder.".into(), Instant::now()));
        }
        if !app.settings.welcomed && app.screenshot.is_none() {
            app.ext.welcome = true;
        }
        if app.screenshot.is_none() && crate::platform::needs_full_disk_access() {
            app.message = Some((
                "QuickFind can't see Mail, Messages and other protected folders. Turn on QuickFind in System Settings > Privacy & Security > Full Disk Access, then open QuickFind again.".into(),
                Instant::now(),
            ));
            // Ask once, on the first run; after that the message is enough.
            if !app.settings.welcomed {
                crate::platform::open_full_disk_settings();
            }
        }
        app.refresh_drives();
        start.apply(&mut app);
        app
    }

    fn create(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        let settings = Settings::load();
        crate::locale::set_date_override(&settings.date_format);
        settings.apply_rules();
        setup_style(&cc.egui_ctx, settings.dark, &settings.accent);
        cc.egui_ctx.set_zoom_factor(settings.zoom);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let index = Arc::new(RwLock::new(Index::default()));
        let progress = Arc::new(Progress::default());
        let (req_tx, req_rx) = channel();
        let (rep_tx, rep_rx) = channel();
        let (task_tx, task_rx) = channel();
        search::spawn(index.clone(), req_rx, rep_tx, cc.egui_ctx.clone());
        start_indexing(index.clone(), progress.clone(), cc.egui_ctx.clone(), screenshot.is_some());
        crate::custom::set(&settings.actions);
        if screenshot.is_none() {
            crate::content::set_folders(&settings.content_folders);
        }
        if screenshot.is_none() {
            settings.apply_hotkey();
            crate::telemetry::set(settings.telemetry, settings.crash_upload);
            crate::telemetry::start();
            let c = cc.egui_ctx.clone();
            crate::tray::start(move |ev| {
                match ev {
                    crate::tray::Event::Hotkey if crate::tray::HOTKEY_LAUNCHER.load(Ordering::Relaxed) => launcher::on_hotkey(&c),
                    crate::tray::Event::Show | crate::tray::Event::Hotkey => {
                        launcher::EXPAND_PENDING.store(true, Ordering::Relaxed);
                        c.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        c.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        c.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    crate::tray::Event::Exit => c.send_viewport_cmd(egui::ViewportCommand::Close),
                }
                c.request_repaint();
            });
        }
        // Quiet check for a new release (never while taking screenshots).
        let history = crate::history::load(settings.history);
        crate::frecency::init(settings.history);
        let updater = crate::update::Updater::start(cc.egui_ctx.clone(), settings.update_check && screenshot.is_none());
        App {
            index,
            progress,
            req_tx,
            rep_rx,
            query: String::new(),
            opts: settings.opts,
            filter: 0,
            sort: SortKey::Name,
            ascending: true,
            ids: Vec::new(),
            ids_epoch: 0,
            error: None,
            millis: 0,
            serial: 0,
            shown_serial: 0,
            last_req: None,
            last_sent: Instant::now() - Duration::from_secs(10),
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            results_focus: false,
            scroll_to: None,
            columns: settings.columns,
            status_bar: settings.status_bar,
            show_help: false,
            show_about: false,
            show_options: false,
            opt_tab: 0,
            opt_find: String::new(),
            actions_text: settings.actions.join("\n"),
            focus_search: true,
            title: String::new(),
            screenshot,
            frame: 0,
            shot_sent: false,
            bookmarks: bookmarks::load(),
            message: None,
            settings,
            preview: None,
            preview_for: None,
            rename: None,
            confirm_delete: None,
            icons: Default::default(),
            size_f: 0,
            date_f: 0,
            history,
            fuzzy: false,
            launch: Default::default(),
            shell_host: None,
            shell_rect: Default::default(),
            task_tx,
            task_rx,
            tabs: vec![Tab::default()],
            tab: 0,
            batch: None,
            quitting: false,
            location: None,
            show_palette: false,
            palette_query: String::new(),
            palette_idx: 0,
            drive_labels: Vec::new(),
            start_with_windows: enforce_startup_policy(),
            copied_path: false,
            prev_total: 0,
            theme_dirty: false,
            auto_select: false,
            updater,
            show_update: false,
            update_apply: false,
            ext: Extras::default(),
        }
    }

    /// Write the current choices to disk.
    fn save_settings(&mut self) {
        self.settings.columns = self.columns;
        self.settings.status_bar = self.status_bar;
        self.settings.opts = self.opts;
        self.settings.save();
    }

    /// The search sent to the engine: type filter + size chip + date chip + what was typed.
    fn search_text(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        let f = FILTERS[self.filter].1;
        if !f.is_empty() {
            parts.push(f);
        }
        if self.size_f > 0 {
            parts.push(bar::SIZES[self.size_f].1);
        }
        if self.date_f > 0 {
            parts.push(bar::DATES[self.date_f].1);
        }
        let q = self.query.trim();
        if parts.is_empty() && !(self.settings.content_search && !q.is_empty()) {
            return self.query.clone();
        }
        let typed = if q.is_empty() {
            String::new()
        } else if self.settings.content_search {
            format!("content:\"{}\"", q.replace('"', ""))
        } else {
            format!("<{}>", self.query)
        };
        let mut out = parts.join(" ");
        if !typed.is_empty() {
            out.push(' ');
            out.push_str(&typed);
        }
        out
    }

    fn cur_tab(&self) -> Tab {
        Tab {
            query: self.query.clone(),
            filter: self.filter,
            size_f: self.size_f,
            date_f: self.date_f,
            sort: self.sort,
            ascending: self.ascending,
        }
    }

    fn load_tab(&mut self, t: Tab) {
        self.query = t.query;
        self.filter = t.filter;
        self.size_f = t.size_f;
        self.date_f = t.date_f;
        self.sort = t.sort;
        self.ascending = t.ascending;
        self.focus_search = true;
    }

    fn switch_tab(&mut self, i: usize) {
        if i == self.tab || i >= self.tabs.len() {
            return;
        }
        self.tabs[self.tab] = self.cur_tab();
        self.tab = i;
        let t = self.tabs[i].clone();
        self.load_tab(t);
    }

    fn new_tab(&mut self) {
        self.tabs[self.tab] = self.cur_tab();
        self.tabs.push(Tab::default());
        self.tab = self.tabs.len() - 1;
        self.load_tab(Tab::default());
    }

    fn close_tab(&mut self, i: usize) {
        if self.tabs.len() < 2 || i >= self.tabs.len() {
            return;
        }
        self.tabs[self.tab] = self.cur_tab();
        self.tabs.remove(i);
        self.tab = if self.tab > i || self.tab >= self.tabs.len() { self.tab.saturating_sub(1).min(self.tabs.len() - 1) } else { self.tab };
        let t = self.tabs[self.tab].clone();
        self.load_tab(t);
    }

    fn zip_selection(&mut self, id: u32) {
        let paths = if self.selected.contains(&id) { self.selected_paths() } else { vec![self.entry_text(id, 0)] };
        let Some(dest) = rfd::FileDialog::new().set_file_name("archive.zip").add_filter("Zip", &["zip"]).save_file() else { return };
        let tx = self.task_tx.clone();
        self.message = Some(("Zipping...".into(), Instant::now()));
        std::thread::spawn(move || {
            let _ = tx.send(crate::actions::zip(&paths, &dest));
        });
    }

    /// Keep the theme in step with Windows (when chosen) and remember the zoom the user picked.
    fn follow_display(&mut self, ctx: &egui::Context) {
        if self.settings.follow_system {
            if let Some(t) = ctx.system_theme() {
                let dark = t == egui::Theme::Dark;
                if dark != self.settings.dark {
                    self.settings.dark = dark;
                    self.theme_dirty = true;
                }
            }
        }
        let z = ctx.zoom_factor().clamp(crate::settings::ZOOM_MIN, crate::settings::ZOOM_MAX);
        if (z - ctx.zoom_factor()).abs() > 0.001 {
            ctx.set_zoom_factor(z);
        }
        if (z - self.settings.zoom).abs() > 0.001 && !ctx.input(|i| i.any_touches()) {
            self.settings.zoom = z;
            self.save_settings();
        }
    }

    /// Undo the last rename or move (on a worker thread; a cross-drive move can take a while).
    fn undo_last(&mut self) {
        let tx = self.task_tx.clone();
        self.message = Some(("Undoing...".into(), Instant::now()));
        std::thread::spawn(move || {
            let _ = tx.send(crate::undo::undo());
        });
    }

    fn remember_query(&mut self) {
        let q = self.query.clone();
        crate::history::push(&mut self.history, &q, self.settings.history);
    }

    /// Ready-made searches: biggest files/folders, duplicates, empty folders, changed today.
    fn quick_view(&mut self, which: u8) {
        self.filter = 0;
        self.size_f = 0;
        self.date_f = 0;
        self.query.clear();
        self.ascending = false;
        self.sort = SortKey::Size;
        match which {
            0 => self.query = "file:".into(),
            1 => self.query = "folder:".into(),
            2 => {
                self.query = "dupe: file:".into();
                self.sort = SortKey::Name;
                self.ascending = true;
            }
            3 => {
                self.query = "empty:".into();
                self.sort = SortKey::Name;
                self.ascending = true;
            }
            _ => {
                self.date_f = 1;
                self.sort = SortKey::Modified;
            }
        }
        self.focus_search = true;
    }

    /// Copy or move the selection (or the clicked row) into a folder chosen by the user.
    fn transfer_to(&mut self, id: u32, mv: bool) {
        let paths = if self.selected.contains(&id) { self.selected_paths() } else { vec![self.entry_text(id, 0)] };
        let Some(dest) = rfd::FileDialog::new().set_title(if mv { "Move to folder" } else { "Copy to folder" }).pick_folder() else {
            return;
        };
        let tx = self.task_tx.clone();
        self.message = Some((if mv { "Moving..." } else { "Copying..." }.into(), Instant::now()));
        std::thread::spawn(move || {
            let _ = tx.send(crate::actions::transfer(&paths, &dest, mv));
        });
    }

    /// A folder dropped on the window searches inside it; a file searches for its name.
    fn handle_drops(&mut self, ctx: &egui::Context) {
        if self.dialog_open() {
            return;
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let Some(p) = f.path else { continue };
            self.query = if p.is_dir() {
                format!("\"{}{}\"", crate::platform::trim_sep(&p.display().to_string()), crate::platform::SEP)
            } else {
                p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            };
            self.remember_query();
            self.focus_search = true;
        }
    }

    /// Plain words of the search, shown highlighted in the names.
    fn highlight_terms(&self) -> Vec<String> {
        if self.opts.regex {
            return Vec::new();
        }
        let mut out = Vec::new();
        for tok in self.query.split_whitespace() {
            if tok.starts_with('!') || tok.contains(':') || tok.contains(crate::platform::is_sep) {
                continue;
            }
            for part in tok.split(['|', '*', '?', '<', '>', '"']) {
                if part.is_empty() {
                    continue;
                }
                out.push(part.to_ascii_lowercase());
                if let Some((pieces, ext)) = crate::query::split_parts(part) {
                    out.extend(pieces.into_iter().chain(ext).map(|p| p.to_ascii_lowercase()));
                }
            }
        }
        out
    }

    fn pump_search(&mut self) {
        let (generation, epoch, ready) = {
            let idx = self.index.read();
            (idx.generation, idx.epoch, idx.ready)
        };
        let req = Request {
            text: self.search_text(),
            opts: self.opts,
            sort: self.sort,
            ascending: self.ascending,
            generation,
            epoch,
            serial: 0,
            root: self.location.clone(),
        };
        let changed_query = match &self.last_req {
            None => true,
            Some(l) => {
                l.text != req.text
                    || l.opts != req.opts
                    || l.sort != req.sort
                    || l.ascending != req.ascending
                    || l.epoch != req.epoch
                    || l.root != req.root
            }
        };
        let changed_gen = self.last_req.as_ref().is_some_and(|l| l.generation != req.generation);
        let wait = if ready { Duration::from_millis(300) } else { Duration::from_millis(1000) };
        if changed_query || (changed_gen && self.last_sent.elapsed() >= wait) {
            if changed_query {
                let was_empty = self.last_req.as_ref().is_none_or(|l| l.text.trim().is_empty());
                if was_empty && !req.text.trim().is_empty() {
                    crate::telemetry::count(crate::telemetry::Event::Search);
                }
                self.selected.clear();
                self.anchor = None;
                self.cursor = None;
                self.scroll_to = Some(0);
            }
            self.serial += 1;
            let mut r = req.clone();
            r.serial = self.serial;
            crate::search::LATEST.store(r.serial, Ordering::Relaxed);
            let _ = self.req_tx.send(r);
            self.last_req = Some(req);
            self.last_sent = Instant::now();
        }
        while let Ok(rep) = self.rep_rx.try_recv() {
            if rep.serial >= self.shown_serial {
                self.shown_serial = rep.serial;
                self.ids = rep.ids;
                self.ids_epoch = rep.epoch;
                self.error = rep.error;
                self.millis = rep.millis;
                self.fuzzy = rep.fuzzy;
            }
        }
    }

    /// Keep the preview pane in step with the selection.
    fn refresh_preview(&mut self, ctx: &egui::Context) {
        let want = if self.settings.preview && self.selected.len() == 1 { self.selected.iter().next().copied() } else { None };
        if want == self.preview_for {
            return;
        }
        match &self.preview {
            Some(Preview { body: Body::Image(uri), .. }) => ctx.forget_image(uri),
            Some(Preview { body: Body::Pdf(state), .. }) => {
                if let preview::PdfState::Ready { uri, .. } = &*state.lock() {
                    ctx.forget_image(uri);
                }
            }
            _ => {}
        }
        self.copied_path = false;
        self.preview = want.and_then(|id| preview::build(&self.index.read(), id, ctx));
        self.preview_for = want;
    }

    fn entry_text(&self, id: u32, what: u8) -> String {
        let idx = self.index.read();
        match idx.entries.get(id as usize) {
            Some(e) => match what {
                0 => idx.full_path(e),
                1 => idx.name(e).to_string(),
                _ => idx.dir_path(e).to_string(),
            },
            None => String::new(),
        }
    }

    fn selected_paths(&self) -> Vec<String> {
        let idx = self.index.read();
        self.ids
            .iter()
            .filter(|i| self.selected.contains(i))
            .filter_map(|i| idx.entries.get(*i as usize).map(|e| idx.full_path(e)))
            .collect()
    }

    /// One-off messages from background work: a damaged index, a hotkey clash.
    fn notices(&mut self) {
        if crate::index::DAMAGED_NOTICE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.message = Some((
                "The saved index was damaged, so QuickFind is rebuilding it. Results fill in as the scan runs.".into(),
                Instant::now(),
            ));
        }
        let (serial, status) = crate::tray::hotkey_status();
        if serial != self.ext.hotkey_seen {
            self.ext.hotkey_seen = serial;
            if let Some(Err(msg)) = status {
                self.message = Some((msg, Instant::now()));
            }
        }
    }

    /// Selected ids in list order.
    fn selected_ids(&self) -> Vec<u32> {
        self.ids.iter().copied().filter(|i| self.selected.contains(i)).collect()
    }

    fn first_selected(&self) -> Option<u32> {
        self.ids.iter().copied().find(|i| self.selected.contains(i))
    }

    fn start_rename(&mut self, id: u32) {
        self.rename = Some((id, self.entry_text(id, 1)));
    }

    fn start_delete(&mut self, id: u32) {
        let paths = if self.selected.contains(&id) { self.selected_paths() } else { vec![self.entry_text(id, 0)] };
        self.confirm_delete = Some(paths);
    }

    fn apply(&mut self, ctx: &egui::Context, a: RowAction) {
        match a {
            RowAction::Click { row, id, ctrl, shift } => {
                self.results_focus = true;
                if shift {
                    let from = self.anchor.unwrap_or(row);
                    let (lo, hi) = (from.min(row), from.max(row));
                    if !ctrl {
                        self.selected.clear();
                    }
                    self.selected.extend(self.ids[lo..=hi].iter().copied());
                } else if ctrl {
                    if !self.selected.remove(&id) {
                        self.selected.insert(id);
                    }
                    self.anchor = Some(row);
                } else {
                    self.selected.clear();
                    self.selected.insert(id);
                    self.anchor = Some(row);
                }
                self.cursor = Some(row);
            }
            RowAction::Open(id) => open(&self.entry_text(id, 0)),
            RowAction::OpenWith(id) => crate::actions::open_with(&self.entry_text(id, 0)),
            RowAction::OpenPath(id) => open_path(&self.entry_text(id, 0)),
            RowAction::CopyFull(id) => {
                let mut paths = self.selected_paths();
                if paths.is_empty() {
                    paths.push(self.entry_text(id, 0));
                }
                ctx.copy_text(paths.join("\r\n"));
            }
            RowAction::CopyName(id) => ctx.copy_text(self.entry_text(id, 1)),
            RowAction::CopyPath(id) => ctx.copy_text(self.entry_text(id, 2)),
            RowAction::CopyTo(id) => self.transfer_to(id, false),
            RowAction::MoveTo(id) => self.transfer_to(id, true),
            RowAction::CopyFiles(id) => {
                let paths = if self.selected.contains(&id) { self.selected_paths() } else { vec![self.entry_text(id, 0)] };
                let msg = match crate::actions::copy_files_to_clipboard(&paths) {
                    Ok(()) => format!("Copied {} file(s) - paste them in Explorer, e-mail or chat", paths.len()),
                    Err(e) => e,
                };
                self.message = Some((msg, Instant::now()));
            }
            RowAction::DragOut(id) => {
                if !self.selected.contains(&id) {
                    self.selected.clear();
                    self.selected.insert(id);
                }
                let paths = self.selected_paths();
                crate::telemetry::count(crate::telemetry::Event::DragOut);
                if let Err(e) = crate::actions::drag_out(&paths) {
                    self.message = Some((e, Instant::now()));
                }
            }
            RowAction::Zip(id) => self.zip_selection(id),
            RowAction::Custom(id, n) => {
                if !self.selected.contains(&id) {
                    self.selected.clear();
                    self.selected.insert(id);
                }
                self.run_custom(n);
            }
            RowAction::BatchRename(id) => {
                let paths = if self.selected.contains(&id) { self.selected_paths() } else { vec![self.entry_text(id, 0)] };
                self.batch = Some(Batch { paths, find: String::new(), with: String::new(), number: true });
            }
            RowAction::Rename(id) => self.start_rename(id),
            RowAction::Delete(id) => self.start_delete(id),
            RowAction::Properties(id) => crate::actions::properties(&self.entry_text(id, 0)),
            RowAction::FitColumns => self.ext.table_gen += 1,
            RowAction::Sort(k) => {
                if self.sort == k {
                    self.ascending = !self.ascending;
                } else {
                    self.sort = k;
                    // Sizes and dates start with the largest/newest, names with A.
                    self.ascending = matches!(k, SortKey::Name | SortKey::Path | SortKey::Extension);
                }
            }
        }
    }

    fn move_cursor(&mut self, delta: i64, extend: bool) {
        if self.ids.is_empty() {
            return;
        }
        let last = self.ids.len() as i64 - 1;
        let cur = self.cursor.map(|c| c as i64).unwrap_or(-1);
        let next = (cur + delta).clamp(0, last) as usize;
        if extend {
            let from = self.anchor.unwrap_or(next);
            self.selected.clear();
            let (lo, hi) = (from.min(next), from.max(next));
            self.selected.extend(self.ids[lo..=hi].iter().copied());
        } else {
            self.selected.clear();
            self.selected.insert(self.ids[next]);
            self.anchor = Some(next);
        }
        self.cursor = Some(next);
        self.scroll_to = Some(next);
    }

    fn dialog_open(&self) -> bool {
        self.show_options
            || self.show_help
            || self.show_about
            || self.show_update
            || self.show_palette
            || self.ext.welcome
            || self.rename.is_some()
            || self.confirm_delete.is_some()
            || self.batch.is_some()
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if self.dialog_open() {
            return;
        }
        let typing = ctx.memory(|m| m.focused().is_some()) && !self.results_focus;
        let (down, up, pgdn, pgup, home, end, enter, shift, cmd, alt, f2, del) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::PageDown),
                i.key_pressed(Key::PageUp),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.key_pressed(Key::Enter),
                i.modifiers.shift,
                i.modifiers.command,
                i.modifiers.alt,
                i.key_pressed(Key::F2),
                i.key_pressed(Key::Delete),
            )
        });
        // The more specific shortcuts first: Ctrl+C below would also match Ctrl+Shift+C.
        let (copy_names, copy_folders, admin_open, show_folder) = ctx.input_mut(|i| {
            use egui::Modifiers as M;
            (
                i.consume_key(M::COMMAND | M::SHIFT, Key::C),
                i.consume_key(M::COMMAND | M::ALT, Key::C),
                i.consume_key(M::COMMAND | M::SHIFT, Key::Enter),
                i.consume_key(M::COMMAND, Key::Enter),
            )
        });
        let enter = enter && !admin_open && !show_folder;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
            self.show_help = !self.show_help;
        }
        // Ctrl+Z undoes the last rename or move, unless the search box is being edited (it has its own undo).
        if !typing && crate::undo::label().is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Z)) {
            self.undo_last();
        }
        // Ctrl+1..Ctrl+9 open the saved searches in sidebar order (pinned first).
        let numbered = ctx.input_mut(|i| {
            [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9]
                .iter()
                .position(|k| i.consume_key(egui::Modifiers::COMMAND, *k))
        });
        if let Some(b) = numbered.and_then(|n| self.bookmarks.get(n).cloned()) {
            self.query = b.query;
            self.filter = b.filter;
            self.focus_search = true;
            self.results_focus = false;
        }
        let toggles = ctx.input_mut(|i| {
            [Key::I, Key::B, Key::U, Key::M, Key::R, Key::F, Key::A, Key::C, Key::D, Key::T, Key::W, Key::K].map(|k| {
                // Ctrl+A / Ctrl+C belong to the search box (and any other text field) while it is
                // being edited; otherwise they select every result and copy the full path.
                if !self.results_focus && (k == Key::A || k == Key::C) {
                    false
                } else {
                    i.consume_key(egui::Modifiers::COMMAND, k)
                }
            })
        });
        if toggles[11] {
            self.show_palette = !self.show_palette;
            self.palette_query.clear();
        }
        if toggles[9] {
            self.new_tab();
        }
        if toggles[10] {
            self.close_tab(self.tab);
        }
        if toggles[8] {
            bookmarks::add(&mut self.bookmarks, &self.query, self.filter, FILTERS[self.filter].0);
            self.message = Some(("Bookmark added".into(), Instant::now()));
        }
        if toggles[..5].iter().any(|t| *t) {
            let o = &mut self.opts;
            for (on, flag) in toggles[..5].iter().zip([&mut o.case, &mut o.whole_word, &mut o.path, &mut o.diacritics, &mut o.regex]) {
                if *on {
                    *flag = !*flag;
                }
            }
            self.save_settings();
        }
        if toggles[5] {
            self.focus_search = true;
            self.results_focus = false;
        }
        if self.results_focus && toggles[6] {
            self.selected = self.ids.iter().copied().collect();
        }
        if self.results_focus && toggles[7] {
            ctx.copy_text(self.selected_paths().join("\r\n"));
        }
        if copy_names || copy_folders || admin_open || show_folder {
            // From the search box these act on the first result, in the list on the selection.
            let ids: Vec<u32> = if self.results_focus && !self.selected.is_empty() {
                self.ids.iter().copied().filter(|i| self.selected.contains(i)).collect()
            } else {
                self.ids.get(self.cursor.unwrap_or(0)).copied().into_iter().collect()
            };
            if copy_names || copy_folders {
                let what = if copy_names { 1 } else { 2 };
                let mut parts: Vec<String> = ids.iter().map(|id| self.entry_text(*id, what)).collect();
                parts.dedup();
                if !parts.is_empty() {
                    ctx.copy_text(parts.join("\r\n"));
                    let msg = if copy_names { "Name copied" } else { "Folder path copied" };
                    self.message = Some((msg.into(), Instant::now()));
                }
            }
            if let Some(id) = ids.first() {
                if show_folder {
                    open_path(&self.entry_text(*id, 0));
                } else if admin_open {
                    crate::platform::open_as_admin(&self.entry_text(*id, 0));
                }
            }
            return;
        }
        if typing && (down || enter) {
            self.remember_query();
        }
        if typing && down {
            self.results_focus = true;
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("results-focus")));
            self.move_cursor(if self.cursor.is_none() { 1 } else { 0 }, false);
            return;
        }
        if !self.results_focus {
            if enter && !self.ids.is_empty() {
                open(&self.entry_text(self.ids[self.cursor.unwrap_or(0)], 0));
            }
            return;
        }
        if down {
            self.move_cursor(1, shift);
        }
        if up {
            if self.cursor == Some(0) && !shift {
                self.results_focus = false;
                self.focus_search = true;
            } else {
                self.move_cursor(-1, shift);
            }
        }
        if pgdn {
            self.move_cursor(20, shift);
        }
        if pgup {
            self.move_cursor(-20, shift);
        }
        if home && !cmd {
            self.move_cursor(-(self.ids.len() as i64), shift);
        }
        if end && !cmd {
            self.move_cursor(self.ids.len() as i64, shift);
        }
        if f2 {
            if let Some(id) = self.first_selected() {
                self.start_rename(id);
            }
        }
        if del && !self.selected.is_empty() {
            if let Some(id) = self.first_selected() {
                self.start_delete(id);
            }
        }
        if enter && alt {
            if let Some(id) = self.first_selected() {
                crate::actions::properties(&self.entry_text(id, 0));
            }
        } else if enter {
            for p in self.selected_paths().into_iter().take(16) {
                open(&p);
            }
        }
    }
}

impl App {
    /// Load, move, hide or drop the Windows preview handler to match the inspector this frame.
    /// It is hidden while a menu or dialog covers it, because a child window draws above them.
    fn place_shell_preview(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let want = match (&self.preview, self.shell_rect.get()) {
            (Some(Preview { body: Body::Shell(ext), path, .. }), Some(rect)) if !self.launch.on => Some((path.clone(), ext.clone(), rect)),
            _ => None,
        };
        let Some((path, ext, rect)) = want else {
            // Keep a loaded preview while it is only covered, drop it once the selection moves on.
            let keep = matches!(&self.preview, Some(Preview { body: Body::Shell(_), path, .. }) if self.shell_host.as_ref().is_some_and(|h| &h.path == path));
            if keep {
                if let Some(h) = self.shell_host.as_mut() {
                    h.place(None);
                }
            } else {
                self.shell_host = None;
            }
            return;
        };
        if self.shell_host.as_ref().is_some_and(|h| h.path != path) {
            self.shell_host = None;
        }
        if self.shell_host.is_none() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let parent = match frame.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
                _ => return,
            };
            self.shell_host = crate::shell_preview::Host::open(parent, &path, &ext);
            if self.shell_host.is_some() {
                crate::telemetry::count(crate::telemetry::Event::Preview);
            }
            if self.shell_host.is_none() {
                self.preview = self.preview.take().map(|mut p| {
                    p.body = Body::Note("No preview for this file".into());
                    p
                });
                return;
            }
        }
        let covered = ctx.memory(|m| {
            m.areas()
                .visible_layer_ids()
                .into_iter()
                .any(|l| l.order != egui::Order::Background && m.area_rect(l.id).is_some_and(|r| r.intersects(rect)))
        });
        let ppp = ctx.pixels_per_point();
        let px = [(rect.left() * ppp) as i32, (rect.top() * ppp) as i32, (rect.right() * ppp) as i32, (rect.bottom() * ppp) as i32];
        if let Some(h) = self.shell_host.as_mut() {
            h.place((!covered).then_some(px));
        }
    }
}

/// Open a file and remember it, so files opened often rank higher.
impl App {
    /// Run custom action `n` on the selected files.
    pub(super) fn run_custom(&mut self, n: usize) {
        let paths = self.selected_paths();
        let msg = if paths.is_empty() {
            "Select one or more files first".to_string()
        } else {
            crate::custom::run(n, &paths).unwrap_or_else(|e| e)
        };
        self.message = Some((msg, Instant::now()));
    }
}

pub(crate) fn open(path: &str) {
    crate::telemetry::count(crate::telemetry::Event::Open);
    crate::frecency::record(path);
    crate::platform::open(path);
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::tray::remove();
        if self.settings.history.effective() != crate::history::Mode::Keep {
            self.history.clear();
            crate::history::forget_file();
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::snap::hook(ctx, frame);
        self.follow_display(ctx);
        if self.theme_dirty {
            theme::apply(ctx, self.settings.dark, &self.settings.accent);
            self.theme_dirty = false;
        }
        if self.auto_select && self.selected.is_empty() && !self.ids.is_empty() && self.ids_epoch == self.index.read().epoch {
            self.selected.insert(self.ids[0]);
            self.auto_select = false;
        }
        self.pump_search();
        self.notices();
        self.sync_taskbar(ctx, frame);
        if self.launcher_frame(ctx) {
            self.place_shell_preview(ctx, frame);
            return;
        }
        self.keyboard(ctx);
        self.refresh_preview(ctx);
        self.handle_drops(ctx);
        while let Ok(m) = self.task_rx.try_recv() {
            self.message = Some((m, Instant::now()));
        }
        if crate::tray::take_exit() {
            self.quitting = true;
        }
        if let Some(folder) = crate::tray::take_handoff() {
            // "Search in QuickFind" on a folder in Explorer, while this copy was already running.
            self.location = Some(folder.to_ascii_lowercase().trim_end_matches(crate::platform::is_sep).to_string());
            self.focus_search = true;
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.settings.background && !self.quitting && self.screenshot.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            crate::platform::trim_soon();
        }
        self.shell_rect.set(None);
        self.layout(ctx);
        self.dialogs(ctx);
        self.palette_window(ctx);
        self.update_window(ctx);
        self.place_shell_preview(ctx, frame);
        if self.show_help {
            crate::widgets::modal_backdrop(ctx, &theme::get(ctx), "help-modal");
            egui::Window::new("Search Syntax").order(egui::Order::Foreground).open(&mut self.show_help).default_width(460.0).show(
                ctx,
                |ui| {
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        ui.monospace(crate::help::SYNTAX);
                    });
                },
            );
        }
        let mut check = false;
        if self.show_about {
            crate::widgets::modal_backdrop(ctx, &theme::get(ctx), "about-modal");
            egui::Window::new(format!("About {APP_NAME}"))
                .order(egui::Order::Foreground)
                .open(&mut self.show_about)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading(APP_NAME);
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Find files and folders by name, instantly.");
                    ui.add_space(6.0);
                    if ui.button("Check for updates\u{2026}").clicked() {
                        check = true;
                    }
                });
        }
        if check {
            self.show_about = false;
            self.check_for_updates();
        }
        self.screenshot_step(ctx);
        if self.progress.running.load(Ordering::Relaxed)
            || crate::content::RUNNING.load(Ordering::Relaxed)
            || crate::watch::CATCHING_UP.load(Ordering::Relaxed)
        {
            ctx.request_repaint_after(Duration::from_millis(60));
        } else if self.serial > self.shown_serial {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

impl App {
    /// Keep the window title and the Windows taskbar button in step with scanning and slow searches.
    fn sync_taskbar(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let title = self.window_title();
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if self.screenshot.is_none() {
            let mode = self.taskbar_mode();
            crate::taskbar::show(frame, mode);
            if !matches!(mode, crate::taskbar::Mode::Idle) {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
    }

    /// Title on the window and the taskbar button. Scanning and a slow search stay visible there
    /// even when the window is in the background.
    fn window_title(&self) -> String {
        let prefix = if self.query.is_empty() { String::new() } else { format!("{} - ", self.query) };
        match self.taskbar_mode() {
            crate::taskbar::Mode::Idle => format!("{prefix}{APP_NAME}"),
            crate::taskbar::Mode::Scan { .. } => format!("{prefix}Scanning\u{2026} - {APP_NAME}"),
            crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::Search } => {
                format!("{prefix}Searching\u{2026} - {APP_NAME}")
            }
            crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::Content } => {
                format!("{prefix}Reading file contents\u{2026} - {APP_NAME}")
            }
            crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::CatchUp } => {
                format!("{prefix}Index catching up\u{2026} - {APP_NAME}")
            }
        }
    }

    fn taskbar_mode(&self) -> crate::taskbar::Mode {
        if self.progress.running.load(Ordering::Relaxed) {
            let found = self.progress.found.load(Ordering::Relaxed);
            return crate::taskbar::Mode::Scan { done: crate::taskbar::scan_done(self.progress_fraction(found)), found };
        }
        if self.serial > self.shown_serial && self.last_sent.elapsed() >= Duration::from_millis(250) {
            return crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::Search };
        }
        if crate::content::RUNNING.load(Ordering::Relaxed) {
            return crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::Content };
        }
        if crate::watch::CATCHING_UP.load(Ordering::Relaxed) {
            return crate::taskbar::Mode::Busy { kind: crate::taskbar::Busy::CatchUp };
        }
        crate::taskbar::Mode::Idle
    }
}

impl App {
    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        ctx.request_repaint();
        // About 120 frames, but wait (up to ~15 s) for the loaded index's first results.
        let settled = {
            let idx = self.index.read();
            idx.entries.is_empty() || (idx.ready && self.ids_epoch == idx.epoch && self.shown_serial == self.serial)
        };
        if self.frame >= 120 && (settled || self.frame >= 900) && !self.shot_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.shot_sent = true;
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let _ = buf.save(&path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Start with Windows as policy forces it (fixing the Run entry if needed), else as the user set it.
fn enforce_startup_policy() -> bool {
    let current = crate::sysinfo::startup_enabled();
    match crate::policy::start_with_windows() {
        Some(want) if want != current => {
            crate::sysinfo::set_startup(want);
            want
        }
        _ => current,
    }
}
