//! Opt-in usage counts and crash reports.
//!
//! Nothing is sent unless all of these hold: an address is set up (the TelemetryEndpoint policy, or
//! QF_TELEMETRY_ENDPOINT when the program was built), the DisableTelemetry policy is not set, and the
//! user (or IT, through settings) turned the switch on. Usage is a handful of counters (searches,
//! files opened ...) sent once a day, with the version and system name and no identifier; nothing
//! about file names, paths or search text. Crash reports are sent once, with paths taken out.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Event {
    Search,
    Launcher,
    Open,
    DragOut,
    Preview,
}

const NAMES: [&str; 5] = ["searches", "launcher_opens", "files_opened", "drag_outs", "previews"];
static COUNTS: [AtomicU64; 5] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static USAGE_ON: AtomicBool = AtomicBool::new(false);
static CRASH_ON: AtomicBool = AtomicBool::new(false);

/// Count one use. Cheap; does nothing visible.
pub fn count(ev: Event) {
    COUNTS[ev as usize].fetch_add(1, Ordering::Relaxed);
}

/// Where reports go, if anywhere: policy first, then the address built in. Only https is used.
pub fn endpoint() -> Option<String> {
    let url = crate::policy::get_string("TelemetryEndpoint").or_else(|| option_env!("QF_TELEMETRY_ENDPOINT").map(String::from))?;
    let url = url.trim().to_string();
    url.to_ascii_lowercase().starts_with("https://").then_some(url)
}

/// Whether anything may be sent at all on this PC.
pub fn available() -> bool {
    crate::policy::get_bool("DisableTelemetry") != Some(true) && endpoint().is_some()
}

/// Follow the user's switches (policy has already been applied to them).
pub fn set(usage: bool, crashes: bool) {
    USAGE_ON.store(usage, Ordering::Relaxed);
    CRASH_ON.store(crashes, Ordering::Relaxed);
}

/// The usage report as it would be sent now.
pub fn usage_json() -> String {
    let mut counts = serde_json::Map::new();
    for (name, c) in NAMES.iter().zip(&COUNTS) {
        counts.insert(name.to_string(), c.load(Ordering::Relaxed).into());
    }
    serde_json::json!({
        "kind": "usage",
        "app": "QuickFind",
        "version": crate::update::CURRENT,
        "os": std::env::consts::OS,
        "counts": counts,
    })
    .to_string()
}

fn crash_json(report: &str) -> String {
    serde_json::json!({
        "kind": "crash",
        "app": "QuickFind",
        "version": crate::update::CURRENT,
        "os": std::env::consts::OS,
        "report": redact(report),
    })
    .to_string()
}

/// Take paths out of a crash report: drive paths, UNC paths and home folders become <path>.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, word) in text.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let b = word.as_bytes();
        let start = word.find(|c: char| c.is_ascii_alphabetic() || c == '\\' || c == '/').unwrap_or(0);
        let rest = &word[start..];
        let rb = rest.as_bytes();
        let drive = rb.len() > 2 && rb[0].is_ascii_alphabetic() && rb[1] == b':' && (rb[2] == b'\\' || rb[2] == b'/');
        let unc = rest.starts_with("\\\\");
        let home = rest.starts_with("/home/") || rest.starts_with("/Users/");
        if (drive || unc || home) && !b.is_empty() {
            out.push_str(&word[..start]);
            out.push_str("<path>");
        } else {
            out.push_str(word);
        }
    }
    out
}

/// Start the background sender. Waits a minute after start, sends crash reports not yet sent,
/// then sends usage once a day while the switch is on.
pub fn start() {
    if !available() {
        return;
    }
    std::thread::spawn(|| {
        crate::applog::guard("telemetry", || {
            std::thread::sleep(Duration::from_secs(60));
            if CRASH_ON.load(Ordering::Relaxed) {
                send_crashes();
            }
            loop {
                std::thread::sleep(Duration::from_secs(24 * 60 * 60));
                if USAGE_ON.load(Ordering::Relaxed) && available() && COUNTS.iter().any(|c| c.load(Ordering::Relaxed) > 0) {
                    send_usage();
                }
            }
        });
    });
}

fn send_usage() {
    let Some(url) = endpoint() else { return };
    let body = usage_json();
    match crate::net::post(&url, "application/json", body.as_bytes()) {
        Ok(()) => COUNTS.iter().for_each(|c| c.store(0, Ordering::Relaxed)),
        Err(e) => crate::applog::warn(format!("usage report not sent: {e}")),
    }
}

fn send_crashes() {
    let Some(url) = endpoint() else { return };
    let Ok(rd) = std::fs::read_dir(crate::applog::dir()) else { return };
    for path in rd.flatten().map(|e| e.path()) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if !name.starts_with("crash-") || !name.ends_with(".txt") || name.ends_with(".sent.txt") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match crate::net::post(&url, "application/json", crash_json(&text).as_bytes()) {
            Ok(()) => {
                let _ = std::fs::rename(&path, path.with_file_name(name.replace(".txt", ".sent.txt")));
            }
            Err(e) => {
                crate::applog::warn(format!("crash report not sent: {e}"));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_reports_lose_their_paths() {
        let r = redact("panicked at C:\\Users\\ana\\Documents\\x.rs:3 while reading \\\\server\\share\\a.txt and '/home/ana/b' ok");
        assert_eq!(r, "panicked at <path> while reading <path> and '<path> ok");
        assert_eq!(redact("index 5 out of range"), "index 5 out of range");
    }

    #[test]
    fn usage_holds_counts_only() {
        count(Event::Search);
        let v: serde_json::Value = serde_json::from_str(&usage_json()).unwrap();
        assert_eq!(v["kind"], "usage");
        assert!(v["counts"]["searches"].as_u64().unwrap() >= 1);
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 5, "no identifier or other field crept in: {keys:?}");
    }
}
