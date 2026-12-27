#![cfg_attr(windows, windows_subsystem = "windows")]

mod actions;
mod applog;
mod bookmarks;
mod cli;
mod content;
mod custom;
mod dates;
mod dialog_jump;
mod eventlog;
mod filters;
mod frecency;
mod help;
mod history;
mod hotkey;
mod icons;
mod index;
mod locale;
mod net;
mod platform;
mod policy;
mod preview;
mod props;
mod query;
mod scan;
mod search;
mod settings;
mod shell_preview;
mod snap;
mod startup;
mod sysinfo;
mod table;
mod taskbar;
mod telemetry;
mod theme;
mod tray;
mod trust;
mod ui;
mod undo;
mod update;
mod usn;
mod watch;
mod widgets;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    applog::init();
    if args.iter().any(|a| a.eq_ignore_ascii_case("--query") || a == "-q") {
        std::process::exit(cli::main(&args));
    }
    if args.iter().any(|a| a == "--help" || a == "-h" || a == "/?") {
        cli::help();
    }
    if args.iter().any(|a| a == "--build-index") {
        // Scan every fixed drive, save the index, report and exit (no window).
        let start = std::time::Instant::now();
        let index = std::sync::Arc::new(parking_lot::RwLock::new(index::Index::default()));
        let progress = scan::Progress::default();
        scan::scan_into(&index, &scan::fixed_drives(), &progress);
        let scanned = start.elapsed();
        let idx = index.read();
        let saved = index::save(&idx).is_ok();
        let (n, dirs) = (idx.entries.len(), idx.dirs.len());
        drop(idx);
        // Time searches on the index as reloaded from disk, like a normal start.
        let t = std::time::Instant::now();
        let reloaded = index::load().unwrap_or_default();
        let loaded = reloaded.entries.len();
        let load_secs = t.elapsed().as_secs_f32();
        *index.write() = reloaded;
        let mut report = format!(
            "entries {n} folders {dirs} scan {:.1}s saved {saved} reload {loaded} entries in {load_secs:.1}s\n",
            scanned.as_secs_f32()
        );
        for q in
            ["a", "report", "*.png", "ext:jpg;png", "windows\\ system32\\ .dll", "size:>100mb", "dm:thisweek", "<foo|bar> !node_modules"]
        {
            let (n, ms) = search::time_query(&index, q);
            report.push_str(&format!("{q:>28}  {n:>9} results  {ms:>5} ms\n"));
        }
        let _ = std::fs::write(index::cache_path().with_file_name("last-build.txt"), &report);
        eprint!("{report}");
        return Ok(());
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);

    if args.iter().any(|a| a == "--updated") {
        // Started by the updater: let the old copy finish exiting first, or the
        // single-instance check below would hand over to it and quit.
        update::wait_for_previous_exit(std::time::Duration::from_secs(20));
    }
    let start = ui::StartOptions::from_args(&args);
    if screenshot.is_none() && tray::already_running(start.location.as_deref()) {
        return Ok(()); // the running copy was asked to show itself
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(ui::APP_NAME)
        .with_decorations(false)
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([900.0, 480.0]);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/QuickFind.png")) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        viewport = viewport.with_icon(egui::IconData { rgba: rgba.into_raw(), width: w, height: h });
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(ui::APP_NAME, options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, screenshot, start)))))
}
