//! Background search: filters and sorts the index without blocking the window.

use crate::index::{Entry, Index};
use crate::query::{compile, Options, Query};
use parking_lot::RwLock;
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Path,
    Size,
    Extension,
    Modified,
    Created,
    Attributes,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Request {
    pub text: String,
    pub opts: Options,
    pub sort: SortKey,
    pub ascending: bool,
    pub generation: u64,
    pub epoch: u64,
    pub serial: u64,
    /// Only entries under this drive or folder (lower-case, e.g. "c:").
    pub root: Option<String>,
}

pub struct Reply {
    pub serial: u64,
    pub epoch: u64,
    pub ids: Vec<u32>,
    pub error: Option<String>,
    pub millis: u128,
    /// Fewer than a handful matched exactly, so close spellings follow the exact matches.
    pub fuzzy: bool,
}

/// Items per drive letter (a..z) and in total, refreshed whenever the index changes.
pub static DRIVE_COUNTS: parking_lot::Mutex<[u64; 26]> = parking_lot::const_mutex([0; 26]);
pub static INDEXED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn under_root(root: Option<&str>, idx: &Index, e: &Entry) -> bool {
    let Some(r) = root else { return true };
    if e.dir == crate::index::NONE {
        return idx.fold(e) == r;
    }
    let d = idx.dir_fold(e);
    let sep = crate::platform::SEP as u8;
    d == r || (d.starts_with(r) && (r.as_bytes().last() == Some(&sep) || d.as_bytes().get(r.len()) == Some(&sep)))
}

/// Serial of the newest search the window asked for, and of the one being run.
pub static LATEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RUNNING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// True when a newer search was requested, so slow work (file contents) can stop early.
pub fn stale() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    LATEST.load(Relaxed) != RUNNING.load(Relaxed)
}

pub fn spawn(index: Arc<RwLock<Index>>, rx: Receiver<Request>, tx: Sender<Reply>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let mut name_order: Vec<u32> = Vec::new();
        let mut order_key = (u64::MAX, u64::MAX);
        let mut boost: HashMap<u32, u16> = HashMap::new();
        let mut boost_key = (u64::MAX, u64::MAX, u64::MAX);
        while let Ok(mut req) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                req = newer;
            }
            RUNNING.store(req.serial, std::sync::atomic::Ordering::Relaxed);
            let start = Instant::now();
            let idx = index.read();
            let key = (idx.epoch, idx.generation);
            if key != order_key {
                name_order = (0..idx.entries.len() as u32).collect();
                let entries = &idx.entries;
                name_order.par_sort_unstable_by(|a, b| by_name(&idx, &entries[*a as usize], &entries[*b as usize]));
                order_key = key;
                let mut counts = [0u64; 26];
                let mut total = 0u64;
                for e in entries.iter().filter(|e| !e.deleted) {
                    total += 1;
                    let f = if e.dir == crate::index::NONE { idx.fold(e) } else { idx.dir_fold(e) };
                    let b = f.as_bytes();
                    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_lowercase() {
                        counts[(b[0] - b'a') as usize] += 1;
                    }
                }
                *DRIVE_COUNTS.lock() = counts;
                INDEXED.store(total, std::sync::atomic::Ordering::Relaxed);
            }
            let want = (key.0, key.1, crate::frecency::generation());
            if want != boost_key {
                boost = opened_ids(&idx, &name_order);
                boost_key = want;
            }
            // A bug in matching must not kill the search thread: answer with an error instead.
            let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let found = search(&idx, &name_order, &req.text, &req.opts, req.sort, req.ascending, req.root.as_deref(), &boost, true);
                match found {
                    Err(e) => Reply { serial: req.serial, epoch: idx.epoch, ids: Vec::new(), error: Some(e), millis: 0, fuzzy: false },
                    Ok(f) => Reply {
                        serial: req.serial,
                        epoch: idx.epoch,
                        ids: f.ids,
                        error: None,
                        millis: start.elapsed().as_millis(),
                        fuzzy: f.fuzzy,
                    },
                }
            }));
            let reply = attempt.unwrap_or_else(|_| {
                crate::applog::error(format!("search for {:?} failed", req.text));
                Reply {
                    serial: req.serial,
                    epoch: idx.epoch,
                    ids: Vec::new(),
                    error: Some("This search hit an internal error; details are in Help > Open logs folder.".into()),
                    millis: 0,
                    fuzzy: false,
                }
            });
            drop(idx);
            if tx.send(reply).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
}

/// Entry ids in name order (the order searches filter in).
pub fn name_order(idx: &Index) -> Vec<u32> {
    let mut order: Vec<u32> = (0..idx.entries.len() as u32).collect();
    order.par_sort_unstable_by(|a, b| by_name(idx, &idx.entries[*a as usize], &idx.entries[*b as usize]));
    order
}

/// Entry ids of the files the user opened from QuickFind, with how much each is boosted.
/// `name_order` is sorted by folded name, so each path is found by a binary search on its name.
fn opened_ids(idx: &Index, name_order: &[u32]) -> HashMap<u32, u16> {
    let mut out = HashMap::new();
    for (path, score) in crate::frecency::scores() {
        let name = path.rsplit(crate::platform::is_sep).next().unwrap_or(&path);
        let folded = crate::index::fold(name);
        let start = name_order.partition_point(|&i| idx.fold(&idx.entries[i as usize]) < folded.as_str());
        for &i in &name_order[start..] {
            let e = &idx.entries[i as usize];
            if idx.fold(e) != folded {
                break;
            }
            if !e.deleted && idx.full_path(e) == path {
                out.insert(i, score);
            }
        }
    }
    out
}

/// What a search found.
pub struct Found {
    pub ids: Vec<u32>,
    /// Close spellings of the words typed were added after the exact matches.
    pub fuzzy: bool,
}

/// Fewer exact matches than this, and close spellings are added after them.
const FUZZY_BELOW: usize = 3;

/// One search, exact matches only (the command line and tests).
pub fn run(
    idx: &Index,
    name_order: &[u32],
    text: &str,
    opts: &Options,
    sort_key: SortKey,
    ascending: bool,
    root: Option<&str>,
) -> Result<Vec<u32>, String> {
    search(idx, name_order, text, opts, sort_key, ascending, root, &HashMap::new(), false).map(|f| f.ids)
}

/// One search: match, keep duplicates only for `dupe:`, sort (files opened often or lately first
/// among equally good names), add close spellings when `fuzzy` is on and almost nothing matched,
/// and apply `count:`.
#[allow(clippy::too_many_arguments)]
pub fn search(
    idx: &Index,
    name_order: &[u32],
    text: &str,
    opts: &Options,
    sort_key: SortKey,
    ascending: bool,
    root: Option<&str>,
    boost: &HashMap<u32, u16>,
    fuzzy: bool,
) -> Result<Found, String> {
    let q = compile(text, opts)?;
    let entries = &idx.entries;
    let mut ids: Vec<u32> = name_order
        .par_iter()
        .copied()
        .filter(|&i| {
            let e = &entries[i as usize];
            !e.deleted && under_root(root, idx, e) && (q.is_empty || q.matches(idx, e))
        })
        .collect();
    if q.dupe {
        let mut counts: HashMap<&str, u32> = HashMap::new();
        for &i in &ids {
            *counts.entry(idx.fold(&entries[i as usize])).or_default() += 1;
        }
        ids.retain(|&i| counts[idx.fold(&entries[i as usize])] > 1);
    }
    sort(idx, &q, &mut ids, sort_key, ascending, boost);
    let mut used_fuzzy = false;
    if fuzzy && ids.len() < FUZZY_BELOW && q.count.is_none() && !q.dupe {
        if let Some(words) = q.fuzzy_words() {
            let exact: std::collections::HashSet<u32> = ids.iter().copied().collect();
            let mut close: Vec<(u8, u32)> = name_order
                .par_iter()
                .filter_map(|&i| {
                    let e = &entries[i as usize];
                    // A newer search was typed: stop looking (the reply is thrown away anyway).
                    if e.deleted || exact.contains(&i) || !under_root(root, idx, e) || stale() {
                        return None;
                    }
                    crate::query::fuzzy_distance(&words, idx.fold(e)).map(|d| (d, i))
                })
                .collect();
            if !close.is_empty() {
                used_fuzzy = true;
                let mut extra: Vec<u32> = if sort_key == SortKey::Name {
                    close.par_sort_by_key(|&(d, i)| (d, std::cmp::Reverse(boost.get(&i).copied().unwrap_or(0))));
                    close.into_iter().map(|(_, i)| i).collect()
                } else {
                    let mut v: Vec<u32> = close.into_iter().map(|(_, i)| i).collect();
                    sort(idx, &q, &mut v, sort_key, ascending, boost);
                    v
                };
                ids.append(&mut extra);
            }
        }
    }
    if let Some(n) = q.count {
        ids.truncate(n);
    }
    Ok(Found { ids, fuzzy: used_fuzzy })
}

/// Run one query the way the window does (sorted by name), for timing.
pub fn time_query(index: &Arc<RwLock<Index>>, text: &str) -> (usize, u128) {
    let idx = index.read();
    let start = Instant::now();
    let mut order: Vec<u32> = (0..idx.entries.len() as u32).collect();
    order.par_sort_unstable_by(|a, b| by_name(&idx, &idx.entries[*a as usize], &idx.entries[*b as usize]));
    let sort_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let Ok(q) = compile(text, &Options::default()) else { return (0, 0) };
    let n = order.par_iter().filter(|&&i| q.matches(&idx, &idx.entries[i as usize])).count();
    let _ = sort_ms;
    (n, start.elapsed().as_millis())
}

fn by_name(idx: &Index, a: &Entry, b: &Entry) -> Ordering {
    idx.fold(a).cmp(idx.fold(b)).then_with(|| idx.name(a).cmp(idx.name(b)))
}

fn sort(idx: &Index, q: &Query, ids: &mut [u32], key: SortKey, ascending: bool, boost: &HashMap<u32, u16>) {
    let e = |i: &u32| &idx.entries[*i as usize];
    match key {
        // `ids` are already in name order; a stable sort on the fit keeps that order within each fit.
        // Among equally good fits, files opened often or lately come first.
        SortKey::Name if !q.is_empty => {
            let mut ranked: Vec<(u8, std::cmp::Reverse<u16>, u32)> =
                ids.par_iter().map(|i| (q.rank(idx, e(i)), std::cmp::Reverse(boost.get(i).copied().unwrap_or(0)), *i)).collect();
            ranked.par_sort_by_key(|r| (r.0, r.1));
            for (slot, (_, _, i)) in ids.iter_mut().zip(ranked) {
                *slot = i;
            }
        }
        SortKey::Name => {}
        SortKey::Path => ids.par_sort_by(|a, b| {
            let (x, y) = (e(a), e(b));
            idx.dir_fold(x).cmp(idx.dir_fold(y)).then_with(|| by_name(idx, x, y))
        }),
        SortKey::Size => ids.par_sort_by(|a, b| {
            let size = |x: &Entry| if x.size == crate::index::NO_SIZE { 0 } else { x.size.saturating_add(1) };
            size(e(a)).cmp(&size(e(b)))
        }),
        SortKey::Extension => ids.par_sort_by(|a, b| idx.extension(e(a)).to_lowercase().cmp(&idx.extension(e(b)).to_lowercase())),
        SortKey::Modified => ids.par_sort_by_key(|a| e(a).mtime()),
        SortKey::Created => ids.par_sort_by_key(|a| e(a).ctime()),
        SortKey::Attributes => ids.par_sort_by_key(|a| e(a).attrs),
    }
    if !ascending {
        ids.reverse();
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use crate::index::{Entry, ATTR_DIRECTORY, NONE, NO_SIZE};
    use std::time::Instant;

    /// A synthetic index: `n` files spread over 1,000 folders, with realistic-looking names.
    pub(crate) fn synthetic(n: usize) -> Index {
        const WORDS: [&str; 16] = [
            "report", "invoice", "photo", "backup", "draft", "final", "budget", "notes", "client", "design", "meeting", "scan", "old",
            "copy", "summary", "plan",
        ];
        const EXTS: [&str; 8] = ["docx", "xlsx", "pdf", "jpg", "png", "txt", "zip", "mp4"];
        let mut idx = Index::default();
        let root = crate::index::tests::native("C:");
        idx.set_dir(0, root.clone());
        idx.entries.push(Entry::new(&mut idx.names, &root, NONE, 0, NO_SIZE, 0, 0, ATTR_DIRECTORY));
        let folders = 1_000u32;
        for f in 1..=folders {
            let name = format!("{} {f}", WORDS[f as usize % WORDS.len()]);
            idx.set_dir(f, crate::index::join(&root, &name));
            idx.entries.push(Entry::new(&mut idx.names, &name, 0, f, NO_SIZE, 0, 0, ATTR_DIRECTORY));
        }
        let mut x: u64 = 0x2545_f491_4f6c_dd1d;
        for i in 0..n {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let w1 = WORDS[(x % 16) as usize];
            let w2 = WORDS[((x >> 8) % 16) as usize];
            let ext = EXTS[((x >> 16) % 8) as usize];
            let name = format!("{w1}_{w2}_{i}.{ext}");
            let dir = 1 + (x >> 24) as u32 % folders;
            let t = 133_000_000_000_000_000 + (x >> 20) % 100_000_000_000_000;
            idx.entries.push(Entry::new(&mut idx.names, &name, dir, NONE, (x >> 32) % 50_000_000, t, t, 0x20));
        }
        idx.finalize();
        idx
    }

    /// Run with `cargo test --release -- --ignored --nocapture query_benchmark`.
    /// Fails when the queries together take longer than QF_BENCH_BUDGET_MS (default 4000 ms),
    /// so CI catches a slowdown in the search path.
    #[test]
    #[ignore]
    fn query_benchmark() {
        let n: usize = std::env::var("QF_BENCH_ENTRIES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
        let budget: u128 = std::env::var("QF_BENCH_BUDGET_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(4_000);
        let t = Instant::now();
        let idx = synthetic(n);
        let order = name_order(&idx);
        let records = idx.entries.capacity() * std::mem::size_of::<Entry>();
        let dirs: usize = idx.dirs.iter().map(|d| d.path.len() + d.fold.len() + std::mem::size_of_val(d)).sum();
        let total = records + idx.names.capacity() + dirs + order.capacity() * 4;
        println!(
            "built {} entries in {} ms, {} bytes per entry record, about {} bytes per entry in all \
             (records {} MB, names {} MB, folders {} MB, name order {} MB)",
            idx.entries.len(),
            t.elapsed().as_millis(),
            std::mem::size_of::<Entry>(),
            total / idx.entries.len().max(1),
            records >> 20,
            idx.names.capacity() >> 20,
            dirs >> 20,
            (order.capacity() * 4) >> 20
        );
        let opts = crate::query::Options::default();
        let queries = [
            "report",
            "budget final",
            "invoice | photo",
            "*.pdf",
            "ext:jpg;png",
            "size:>10mb",
            "!draft notes",
            "regex:_9\\d{3}\\.",
            "dm:2022",
        ];
        let mut total = 0u128;
        for q in queries {
            let t = Instant::now();
            let hits = run(&idx, &order, q, &opts, SortKey::Name, true, None).unwrap();
            let ms = t.elapsed().as_millis();
            total += ms;
            println!("{q:<20} {:>8} hits {ms:>6} ms", hits.len());
        }
        let t = Instant::now();
        let hits = run(&idx, &order, "a", &opts, SortKey::Size, false, None).unwrap();
        let ms = t.elapsed().as_millis();
        total += ms;
        println!("{:<20} {:>8} hits {ms:>6} ms (sorted by size)", "a", hits.len());
        let t = Instant::now();
        let found = search(&idx, &order, "budjet summray", &opts, SortKey::Name, true, None, &HashMap::new(), true).unwrap();
        let ms = t.elapsed().as_millis();
        total += ms;
        println!("{:<20} {:>8} hits {ms:>6} ms (close spellings)", "budjet summray", found.ids.len());
        println!("total {total} ms, budget {budget} ms");
        assert!(total <= budget, "search took {total} ms, over the {budget} ms budget");
    }

    #[test]
    fn synthetic_index_searches() {
        let idx = synthetic(2_000);
        let order = name_order(&idx);
        let opts = crate::query::Options::default();
        let all = run(&idx, &order, "", &opts, SortKey::Name, true, None).unwrap().len();
        let pdf = run(&idx, &order, "ext:pdf", &opts, SortKey::Name, true, None).unwrap().len();
        assert!(pdf > 0 && pdf < all, "{pdf} of {all}");
    }

    #[test]
    fn close_spellings_follow_exact_matches() {
        let idx = synthetic(2_000);
        let order = name_order(&idx);
        let opts = crate::query::Options::default();
        let none = HashMap::new();
        // "invoise" matches nothing exactly; with close spellings on, invoices come back.
        assert!(run(&idx, &order, "invoise", &opts, SortKey::Name, true, None).unwrap().is_empty());
        let f = search(&idx, &order, "invoise", &opts, SortKey::Name, true, None, &none, true).unwrap();
        assert!(f.fuzzy && !f.ids.is_empty());
        assert!(f.ids.iter().all(|&i| idx.fold(&idx.entries[i as usize]).contains("invoice")));
        // Plenty of exact matches: no close spellings are added.
        let f = search(&idx, &order, "invoice", &opts, SortKey::Name, true, None, &none, true).unwrap();
        assert!(!f.fuzzy);
        // Regex and filters are never loosened.
        assert!(!search(&idx, &order, "regex:invoise", &opts, SortKey::Name, true, None, &none, true).unwrap().fuzzy);
    }

    #[test]
    fn opened_files_rank_first_among_equal_fits() {
        let idx = synthetic(2_000);
        let order = name_order(&idx);
        let opts = crate::query::Options::default();
        let plain = run(&idx, &order, "budget", &opts, SortKey::Name, true, None).unwrap();
        let last = *plain.last().unwrap();
        let boost: HashMap<u32, u16> = [(last, 50)].into_iter().collect();
        let f = search(&idx, &order, "budget", &opts, SortKey::Name, true, None, &boost, true).unwrap();
        let rank = |i: u32| crate::query::compile("budget", &opts).unwrap().rank(&idx, &idx.entries[i as usize]);
        // The opened file moves to the front of the entries that fit as well as it does.
        let first_same = f.ids.iter().position(|&i| rank(i) == rank(last)).unwrap();
        assert_eq!(f.ids[first_same], last);
    }
}
