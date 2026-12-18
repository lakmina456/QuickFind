//! Settings kept between runs (theme, columns, indexing rules ...), one `key=value` per line.

use crate::query::Options;
use crate::scan::{self, Rules};
use crate::table::Columns;
use std::path::PathBuf;

#[derive(Clone)]
pub struct Settings {
    pub dark: bool,
    pub preview: bool,
    pub status_bar: bool,
    pub compact: bool,
    pub columns: Columns,
    pub opts: Options,
    /// Folder names (or full paths), one per line, left out of the index.
    pub exclude: String,
    pub hide_hidden: bool,
    pub hide_system: bool,
    pub drives_off: Vec<String>,
    /// Folders whose files' text is read ahead of time (see content.rs).
    pub content_folders: Vec<String>,
    pub include_extra: bool,
    /// Closing the window hides it; Ctrl+Alt+Space brings it back.
    pub background: bool,
    pub accent: String,
    /// Leave out junk: Temp, caches, Recycle Bin, ~$ lock files, VCS and node_modules folders.
    pub junk: bool,
    pub hotkey: bool,
    /// The global hotkey's keys, e.g. "Ctrl+Alt+Space".
    pub hotkey_keys: String,
    /// The hotkey opens the compact launcher (top 8 results) rather than the full window.
    pub launcher: bool,
    pub content_search: bool,
    /// Look for a new release on GitHub shortly after start (and daily while running).
    pub update_check: bool,
    /// A release the user chose to skip: no update badge for it (a manual check still shows it).
    pub skip_version: String,
    /// strftime pattern for dates; empty follows the Windows regional format.
    pub date_format: String,
    /// Keep search history between runs, for this session only, or not at all.
    pub history: crate::history::Mode,
    /// Show earlier searches under the search box while typing.
    pub suggest: bool,
    /// The welcome page has been seen (false only on a first start).
    pub welcomed: bool,
    /// Follow the Windows light/dark setting instead of `dark`.
    pub follow_system: bool,
    /// Interface zoom (1.0 = 100%), changed with Ctrl+plus / Ctrl+minus / Ctrl+0.
    pub zoom: f32,
    /// Opt-in: send daily usage counts (only when an address is set up; see telemetry.rs).
    pub telemetry: bool,
    /// Opt-in: send crash reports, with paths taken out.
    pub crash_upload: bool,
    /// Custom actions, each "Name | command" (see custom.rs).
    pub actions: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dark: false,
            preview: false,
            status_bar: true,
            compact: false,
            columns: Columns::default(),
            opts: Options::default(),
            exclude: String::new(),
            hide_hidden: false,
            hide_system: false,
            drives_off: Vec::new(),
            content_folders: Vec::new(),
            include_extra: false,
            background: false,
            accent: "blue".to_string(),
            junk: true,
            hotkey: true,
            hotkey_keys: crate::hotkey::DEFAULT.to_string(),
            launcher: true,
            content_search: false,
            update_check: true,
            skip_version: String::new(),
            date_format: String::new(),
            history: crate::history::Mode::Keep,
            suggest: true,
            welcomed: false,
            follow_system: false,
            zoom: 1.0,
            telemetry: false,
            crash_upload: false,
            actions: Vec::new(),
        }
    }
}

fn file() -> PathBuf {
    crate::index::cache_path().with_file_name("settings.txt")
}

pub const ZOOM_MIN: f32 = 0.6;
pub const ZOOM_MAX: f32 = 2.0;

impl Settings {
    /// The user's settings with policy applied on top (what the app runs with).
    pub fn load() -> Settings {
        let mut s = Settings::load_user();
        crate::policy::apply(&mut s);
        s
    }

    /// The user's own settings from settings.txt, without policy.
    pub fn load_user() -> Settings {
        match std::fs::read_to_string(file()) {
            Ok(text) => Settings::parse(&text).0,
            Err(_) => Settings::default(),
        }
    }

    /// Settings from the text of settings.txt, and how many known settings it held.
    fn parse(text: &str) -> (Settings, usize) {
        // Settings saved by a version before the welcome page: this person is not new.
        let mut s = Settings { welcomed: !text.contains("welcomed="), ..Settings::default() };
        let mut known = 0;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim_end_matches('\r'));
            let b = v == "1";
            known += 1;
            match k {
                "dark" => s.dark = b,
                "preview" => s.preview = b,
                "status_bar" => s.status_bar = b,
                "compact" => s.compact = b,
                "col_path" => s.columns.path = b,
                "col_size" => s.columns.size = b,
                "col_extension" => s.columns.extension = b,
                "col_modified" => s.columns.modified = b,
                "col_created" => s.columns.created = b,
                "col_attributes" => s.columns.attributes = b,
                "case" => s.opts.case = b,
                "whole_word" => s.opts.whole_word = b,
                "path" => s.opts.path = b,
                "diacritics" => s.opts.diacritics = b,
                "regex" => s.opts.regex = b,
                "exclude" => s.exclude = v.replace(';', "\n"),
                "hide_hidden" => s.hide_hidden = b,
                "hide_system" => s.hide_system = b,
                "include_extra" => s.include_extra = b,
                "background" => s.background = b,
                "accent" => s.accent = v.to_string(),
                "junk" => s.junk = b,
                "hotkey" => s.hotkey = b,
                "hotkey_keys" if !v.trim().is_empty() => s.hotkey_keys = v.trim().to_string(),
                "launcher" => s.launcher = b,
                "content_search" => s.content_search = b,
                "update_check" => s.update_check = b,
                "skip_version" => s.skip_version = v.to_string(),
                "date_format" => s.date_format = v.to_string(),
                "history" => s.history = crate::history::Mode::from_setting(v),
                "suggest" => s.suggest = b,
                "welcomed" => s.welcomed = b,
                "follow_system" => s.follow_system = b,
                "zoom" => s.zoom = v.parse::<f32>().ok().filter(|z| z.is_finite()).unwrap_or(1.0).clamp(ZOOM_MIN, ZOOM_MAX),
                "telemetry" => s.telemetry = b,
                "crash_upload" => s.crash_upload = b,
                "action" if crate::custom::parse_line(v).is_some() => s.actions.push(v.trim().to_string()),
                "content_folders" => s.content_folders = v.split(';').filter(|d| !d.trim().is_empty()).map(String::from).collect(),
                "drives_off" => s.drives_off = v.split(';').filter(|d| !d.is_empty()).map(String::from).collect(),
                _ => known -= 1,
            }
        }
        (s, known)
    }

    /// The settings as a file to copy to another PC. What belongs to this PC alone (a release
    /// skipped here, the welcome page having been seen) is left out.
    pub fn export_text(&self) -> String {
        let body: String = self
            .to_text()
            .lines()
            .filter(|l| !l.starts_with("skip_version=") && !l.starts_with("welcomed="))
            .map(|l| format!("{l}\n"))
            .collect();
        format!("# QuickFind {} settings\n{body}", env!("CARGO_PKG_VERSION"))
    }

    /// Settings read from an exported file, keeping this PC's own values for what export leaves out.
    pub fn import_text(text: &str, current: &Settings) -> Result<Settings, String> {
        let (mut s, known) = Settings::parse(text);
        if known == 0 {
            return Err("This is not a QuickFind settings file.".into());
        }
        s.welcomed = true;
        s.skip_version = current.skip_version.clone();
        Ok(s)
    }

    /// Save, keeping the user's own value for anything policy controls.
    pub fn save(&self) {
        if crate::policy::any_set() {
            let mut me = self.clone();
            crate::policy::restore_user_values(&mut me, &Settings::load_user());
            me.write();
        } else {
            self.write();
        }
    }

    fn write(&self) {
        let text = self.to_text();
        if let Some(p) = file().parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(file(), text);
    }

    fn to_text(&self) -> String {
        let f = |b: bool| if b { "1" } else { "0" };
        let c = &self.columns;
        let o = &self.opts;
        let lines = [
            ("dark", f(self.dark).to_string()),
            ("preview", f(self.preview).to_string()),
            ("status_bar", f(self.status_bar).to_string()),
            ("compact", f(self.compact).to_string()),
            ("col_path", f(c.path).to_string()),
            ("col_size", f(c.size).to_string()),
            ("col_extension", f(c.extension).to_string()),
            ("col_modified", f(c.modified).to_string()),
            ("col_created", f(c.created).to_string()),
            ("col_attributes", f(c.attributes).to_string()),
            ("case", f(o.case).to_string()),
            ("whole_word", f(o.whole_word).to_string()),
            ("path", f(o.path).to_string()),
            ("diacritics", f(o.diacritics).to_string()),
            ("regex", f(o.regex).to_string()),
            ("exclude", self.exclude.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(";")),
            ("hide_hidden", f(self.hide_hidden).to_string()),
            ("hide_system", f(self.hide_system).to_string()),
            ("drives_off", self.drives_off.join(";")),
            ("content_folders", self.content_folders.join(";")),
            ("include_extra", f(self.include_extra).to_string()),
            ("background", f(self.background).to_string()),
            ("accent", self.accent.clone()),
            ("junk", f(self.junk).to_string()),
            ("hotkey", f(self.hotkey).to_string()),
            ("hotkey_keys", self.hotkey_keys.clone()),
            ("launcher", f(self.launcher).to_string()),
            ("content_search", f(self.content_search).to_string()),
            ("update_check", f(self.update_check).to_string()),
            ("skip_version", self.skip_version.clone()),
            ("date_format", self.date_format.clone()),
            ("history", self.history.as_setting().to_string()),
            ("suggest", f(self.suggest).to_string()),
            ("welcomed", f(self.welcomed).to_string()),
            ("follow_system", f(self.follow_system).to_string()),
            ("zoom", format!("{:.2}", self.zoom)),
            ("telemetry", f(self.telemetry).to_string()),
            ("crash_upload", f(self.crash_upload).to_string()),
        ];
        let mut out: String = lines.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        for a in &self.actions {
            out.push_str(&format!("action={a}\n"));
        }
        out
    }

    /// Hand the indexing rules to the scanner.
    pub fn apply_rules(&self) {
        let exclude = self
            .exclude
            .lines()
            .map(str::to_string)
            .chain(crate::policy::exclude_folders())
            .map(|l| l.trim().trim_end_matches(crate::platform::is_sep).to_lowercase())
            .filter(|l| !l.is_empty())
            .collect();
        let mut drives_off = self.drives_off.clone();
        drives_off.extend(crate::policy::drives_off());
        scan::set_rules(Rules {
            exclude,
            hide_hidden: self.hide_hidden,
            hide_system: self.hide_system,
            drives_off,
            include_extra: self.include_extra,
            junk: self.junk,
        });
    }
}

impl Settings {
    /// Register (or remove) the global hotkey as these settings say.
    pub fn apply_hotkey(&self) {
        let spec = if self.hotkey {
            let keys = crate::hotkey::parse(&self.hotkey_keys).map(|hk| (hk, self.hotkey_keys.clone())).unwrap_or_else(|e| {
                crate::applog::warn(format!("hotkey setting not usable ({e}); using {}", crate::hotkey::DEFAULT));
                (crate::hotkey::parse(crate::hotkey::DEFAULT).unwrap(), crate::hotkey::DEFAULT.to_string())
            });
            Some(keys)
        } else {
            None
        };
        crate::tray::set_hotkey(spec);
        crate::tray::HOTKEY_LAUNCHER.store(self.launcher, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_keeps_settings_but_not_this_pcs_own() {
        let mut a =
            Settings { dark: true, exclude: "node_modules\nC:\\Temp".into(), hotkey_keys: "Ctrl+Shift+F".into(), ..Settings::default() };
        a.skip_version = "9.9.9".into();
        a.opts.regex = true;
        let text = a.export_text();
        assert!(!text.contains("skip_version") && !text.contains("welcomed"));
        let here = Settings { skip_version: "1.0.0".into(), ..Settings::default() };
        let b = Settings::import_text(&text.replace('\n', "\r\n"), &here).unwrap();
        assert!(b.dark && b.opts.regex && b.welcomed);
        assert_eq!(b.exclude, "node_modules\nC:\\Temp");
        assert_eq!(b.hotkey_keys, "Ctrl+Shift+F");
        assert_eq!(b.skip_version, "1.0.0");
    }

    #[test]
    fn custom_actions_survive_a_save() {
        let s = Settings {
            actions: vec!["VS Code | code {path}".into(), "Copy hash | certutil -hashfile {path} SHA256".into()],
            ..Settings::default()
        };
        let (back, _) = Settings::parse(&s.to_text());
        assert_eq!(back.actions, s.actions);
        let (none, _) = Settings::parse("action=no bar here\n");
        assert!(none.actions.is_empty());
    }

    #[test]
    fn import_refuses_other_files() {
        assert!(Settings::import_text("hello\nworld", &Settings::default()).is_err());
        assert!(Settings::import_text("name=Ann\nage=3", &Settings::default()).is_err());
    }
}
