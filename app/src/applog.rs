//! A small rolling log and crash reports in %LOCALAPPDATA%\QuickFind\logs.
//!
//! - `quickfind.log` holds timestamped lines; at 1 MB it becomes
//!   `quickfind.1.log` (and so on, three files kept).
//! - A panic writes `crash-<time>.txt` with the message, where it happened,
//!   a backtrace, the version and the OS, and leaves a flag so the next start
//!   can tell the user. The ten newest crash reports are kept.
//!
//! Nothing here leaves the PC.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_LOG: u64 = 1024 * 1024;
const KEEP_LOGS: usize = 3;
const KEEP_CRASHES: usize = 10;

static LOCK: Mutex<()> = Mutex::new(());

pub fn dir() -> PathBuf {
    crate::index::cache_path().with_file_name("logs")
}

fn log_file() -> PathBuf {
    dir().join("quickfind.log")
}

fn flag_file() -> PathBuf {
    dir().join("crashed.flag")
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

fn rotate() {
    let f = log_file();
    if std::fs::metadata(&f).map(|m| m.len() < MAX_LOG).unwrap_or(true) {
        return;
    }
    for i in (1..KEEP_LOGS).rev() {
        let from = dir().join(format!("quickfind.{i}.log"));
        let to = dir().join(format!("quickfind.{}.log", i + 1));
        let _ = std::fs::rename(from, to);
    }
    let _ = std::fs::rename(&f, dir().join("quickfind.1.log"));
}

/// Append one line: "time LEVEL message".
pub fn write(level: &str, msg: &str) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::create_dir_all(dir());
    rotate();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_file()) {
        let _ = writeln!(f, "{} {level:<5} {msg}", now());
    }
    crate::eventlog::report(level, msg);
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    write("WARN", msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    write("ERROR", msg.as_ref());
}

fn os_text() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Install the panic hook and note the start in the log.
pub fn init() {
    info(format!("QuickFind {} starting on {}", env!("CARGO_PKG_VERSION"), os_text()));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let report = crash_report(&msg, &place, &thread, &std::backtrace::Backtrace::force_capture().to_string());
        // Only the window's own thread ending is a crash; other threads run under `guard`.
        let _ = save_crash(&report, thread == "main");
        error(format!("panic in thread '{thread}' at {place}: {msg}"));
        default_hook(info);
    }));
}

pub fn crash_report(msg: &str, place: &str, thread: &str, backtrace: &str) -> String {
    format!(
        "QuickFind crash report\n\
         Time: {}\n\
         Version: {}\n\
         System: {}\n\
         Thread: {thread}\n\
         Where: {place}\n\
         Message: {msg}\n\n\
         Backtrace:\n{backtrace}\n\
         This report stays on this PC. Send it to your support team if they ask for it.\n",
        now(),
        env!("CARGO_PKG_VERSION"),
        os_text(),
    )
}

fn save_crash(report: &str, flag: bool) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir())?;
    let name = format!("crash-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let path = dir().join(name);
    std::fs::write(&path, report)?;
    if flag {
        std::fs::write(flag_file(), path.to_string_lossy().as_bytes())?;
    }
    prune_crashes();
    Ok(path)
}

fn prune_crashes() {
    let Ok(rd) = std::fs::read_dir(dir()) else { return };
    let mut crashes: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("crash-") && n.ends_with(".txt")))
        .collect();
    crashes.sort();
    while crashes.len() > KEEP_CRASHES {
        let _ = std::fs::remove_file(crashes.remove(0));
    }
}

/// Run a background thread's work; a panic is logged (with its crash report)
/// instead of taking the whole program down.
pub fn guard<T>(what: &str, f: impl FnOnce() -> T) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => Some(v),
        Err(_) => {
            error(format!("{what} stopped after an internal error"));
            None
        }
    }
}

/// If the last run crashed, return the report's path once (and clear the flag).
pub fn take_crash_notice() -> Option<String> {
    let text = std::fs::read_to_string(flag_file()).ok()?;
    let _ = std::fs::remove_file(flag_file());
    Some(text)
}

/// Open the logs folder in Explorer (creating it first).
pub fn open_dir() {
    let _ = std::fs::create_dir_all(dir());
    crate::platform::open(&dir().to_string_lossy());
}

#[cfg(test)]
mod tests {
    #[test]
    fn report_has_the_facts() {
        let r = super::crash_report("boom", "src/x.rs:1", "main", "frames");
        assert!(r.contains("Message: boom") && r.contains("Where: src/x.rs:1") && r.contains("Thread: main"));
        assert!(r.contains(env!("CARGO_PKG_VERSION")));
    }
}
