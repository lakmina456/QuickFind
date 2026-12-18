//! Files the user opens from QuickFind, so the ones opened often or lately rank higher.
//!
//! Kept like search history: in opened.json when history is kept, in memory only for "this
//! session", and not at all when history is off (or the DisableHistory policy is set).

use crate::history::Mode;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX: usize = 500;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Visit {
    count: u32,
    last: i64,
}

struct Store {
    mode: Mode,
    visits: HashMap<String, Visit>,
}

static STORE: Mutex<Option<Store>> = parking_lot::const_mutex(None);
/// Bumped on every change, so the search thread knows when to look the paths up again.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn file() -> std::path::PathBuf {
    crate::index::cache_path().with_file_name("opened.json")
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Load what was kept and set how it is kept from now on.
pub fn init(mode: Mode) {
    let mode = mode.effective();
    let visits = if mode == Mode::Keep { read() } else { HashMap::new() };
    if mode != Mode::Keep {
        forget_file();
    }
    *STORE.lock() = Some(Store { mode, visits });
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// The history setting changed: keep, keep for this session, or forget everything.
pub fn set_mode(mode: Mode) {
    let mode = mode.effective();
    let mut guard = STORE.lock();
    let store = guard.get_or_insert_with(|| Store { mode, visits: HashMap::new() });
    store.mode = mode;
    match mode {
        Mode::Off => {
            store.visits.clear();
            forget_file();
        }
        Mode::Session => forget_file(),
        Mode::Keep => write(&store.visits),
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Forget every opened file (Privacy > Clear).
pub fn clear() {
    if let Some(s) = STORE.lock().as_mut() {
        s.visits.clear();
    }
    forget_file();
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Note that `path` was opened.
pub fn record(path: &str) {
    let mut guard = STORE.lock();
    let Some(store) = guard.as_mut() else { return };
    if store.mode == Mode::Off || path.is_empty() {
        return;
    }
    let v = store.visits.entry(path.to_string()).or_insert(Visit { count: 0, last: 0 });
    v.count = v.count.saturating_add(1);
    v.last = now();
    prune(&mut store.visits, now());
    if store.mode == Mode::Keep {
        write(&store.visits);
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Every remembered path with its score (higher ranks first).
pub fn scores() -> Vec<(String, u16)> {
    let t = now();
    STORE.lock().as_ref().map_or_else(Vec::new, |s| s.visits.iter().map(|(p, v)| (p.clone(), score(*v, t))).collect())
}

/// Opens count for more when they are recent: full weight today, then less each week and month.
fn score(v: Visit, now: i64) -> u16 {
    let age = (now - v.last).max(0);
    let weight = if age < DAY {
        100
    } else if age < 7 * DAY {
        70
    } else if age < 30 * DAY {
        40
    } else {
        15
    };
    let opens = (v.count.min(1000) as f64 + 1.0).ln();
    ((opens * weight as f64).round() as u32).clamp(1, u16::MAX as u32) as u16
}

/// Keep the `MAX` best-scoring paths.
fn prune(visits: &mut HashMap<String, Visit>, now: i64) {
    if visits.len() <= MAX {
        return;
    }
    let mut all: Vec<(String, u16, i64)> = visits.iter().map(|(p, v)| (p.clone(), score(*v, now), v.last)).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    for (p, ..) in all.into_iter().skip(MAX) {
        visits.remove(&p);
    }
}

fn read() -> HashMap<String, Visit> {
    let Ok(text) = std::fs::read_to_string(file()) else { return HashMap::new() };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text) else { return HashMap::new() };
    map.into_iter()
        .filter_map(|(p, v)| {
            let count = v.get("count")?.as_u64()? as u32;
            let last = v.get("last")?.as_i64()?;
            Some((p, Visit { count, last }))
        })
        .collect()
}

fn write(visits: &HashMap<String, Visit>) {
    let map: serde_json::Map<String, serde_json::Value> =
        visits.iter().map(|(p, v)| (p.clone(), serde_json::json!({ "count": v.count, "last": v.last }))).collect();
    if let Some(dir) = file().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file(), serde_json::Value::Object(map).to_string());
}

fn forget_file() {
    let _ = std::fs::remove_file(file());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_and_frequent_score_higher() {
        let t = 1_000 * DAY;
        let once_today = score(Visit { count: 1, last: t }, t);
        let often_today = score(Visit { count: 9, last: t }, t);
        let once_old = score(Visit { count: 1, last: t - 60 * DAY }, t);
        assert!(often_today > once_today);
        assert!(once_today > once_old);
        assert!(once_old >= 1);
    }

    #[test]
    fn prune_keeps_the_best() {
        let t = 1_000 * DAY;
        let mut v: HashMap<String, Visit> = (0..MAX + 20).map(|i| (format!("f{i}"), Visit { count: 1, last: t - 90 * DAY })).collect();
        v.insert("keep".into(), Visit { count: 50, last: t });
        prune(&mut v, t);
        assert_eq!(v.len(), MAX);
        assert!(v.contains_key("keep"));
    }
}
