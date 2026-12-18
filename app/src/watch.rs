//! Keeps the index current: watches the drives and applies changes in batches.

use crate::index::{fold, Entry, Index, ATTR_DIRECTORY, NO_SIZE};
use crate::scan::{meta_times, read_one, Counter, Local, Progress};
use notify::{RecursiveMode, Watcher};
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Windows dropped change events (or the watcher failed) and the index is being re-read where
/// that happened. The status bar says "Index catching up" while this is set.
pub static CATCHING_UP: AtomicBool = AtomicBool::new(false);

/// A whole drive is re-read at most this often; a later overflow waits until then.
const FULL_COOLDOWN: Duration = Duration::from_secs(300);

/// What the watcher reports.
#[derive(Debug, PartialEq, Eq)]
enum Msg {
    /// Something at this path changed.
    Changed(PathBuf),
    /// Changes under this folder may have been lost: read it again.
    Rescan(PathBuf),
}

/// Start watching `roots`. Runs for the life of the program.
pub fn start(index: Arc<RwLock<Index>>, roots: Vec<String>, progress: Arc<Progress>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || crate::applog::guard("watcher", move || watch_thread(index, roots, progress, ctx)));
}

fn is_root(path: &str, roots: &[String]) -> bool {
    let p = fold(crate::platform::trim_sep(path));
    roots.iter().any(|r| fold(crate::platform::trim_sep(r)) == p)
}

/// Turn one report from the watcher into messages. Windows reports a full change buffer (dropped
/// events) as a change to the watched drive itself, which never changes otherwise; other systems
/// set the rescan flag. An error means anything under its paths, or under every drive, may be stale.
fn classify(res: notify::Result<notify::Event>, roots: &[String]) -> Vec<Msg> {
    let all = || roots.iter().map(|r| Msg::Rescan(PathBuf::from(r))).collect::<Vec<_>>();
    match res {
        Ok(ev) if ev.need_rescan() => {
            if ev.paths.is_empty() {
                all()
            } else {
                ev.paths.into_iter().map(Msg::Rescan).collect()
            }
        }
        Ok(ev) => {
            ev.paths.into_iter().map(|p| if is_root(&p.to_string_lossy(), roots) { Msg::Rescan(p) } else { Msg::Changed(p) }).collect()
        }
        Err(e) => {
            crate::applog::warn(format!("file watcher error: {e}"));
            if e.paths.is_empty() {
                all()
            } else {
                e.paths.into_iter().map(Msg::Rescan).collect()
            }
        }
    }
}

fn watch_thread(index: Arc<RwLock<Index>>, roots: Vec<String>, progress: Arc<Progress>, ctx: eframe::egui::Context) {
    let (tx, rx) = channel::<Msg>();
    let watch_roots = roots.clone();
    let mut watcher = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        for m in classify(res, &watch_roots) {
            let _ = tx.send(m);
        }
    }) {
        Ok(w) => w,
        Err(e) => {
            crate::applog::error(format!("could not start the file watcher: {e}"));
            return;
        }
    };
    for r in &roots {
        if let Err(e) = watcher.watch(&PathBuf::from(format!("{r}\\")), RecursiveMode::Recursive) {
            crate::applog::warn(format!("could not watch {r}: {e}"));
        }
    }
    let cache_dir = crate::index::cache_path().parent().map(|p| fold(&p.to_string_lossy())).unwrap_or_default();
    let mut lookup: Option<HashMap<Box<str>, u32>> = None;
    let mut lookup_epoch = u64::MAX;
    let mut last_full: Option<Instant> = None;
    let mut full_pending = false;
    loop {
        // Wake now and then so a drive re-read held back by the cooldown still happens.
        let first = match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut batch: HashSet<String> = HashSet::new();
        let mut rescan: HashSet<String> = HashSet::new();
        let take = |m: Msg, batch: &mut HashSet<String>, rescan: &mut HashSet<String>| match m {
            Msg::Changed(p) => {
                batch.insert(p.to_string_lossy().into_owned());
            }
            Msg::Rescan(p) => {
                rescan.insert(p.to_string_lossy().into_owned());
            }
        };
        if let Some(m) = first {
            take(m, &mut batch, &mut rescan);
            // Gather changes for a moment so bursts are applied together.
            loop {
                match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(m) => {
                        take(m, &mut batch, &mut rescan);
                        if batch.len() > 50_000 {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
        batch.retain(|p| !fold(p).starts_with(&cache_dir) || cache_dir.is_empty());
        // A folder the index does not know (or a drive) is re-read whole; others on their own.
        let (folders, whole): (Vec<String>, Vec<String>) = {
            let idx = index.read();
            let known = |p: &String| !is_root(p, &roots) && idx.dirs.iter().any(|d| *d.fold == *fold(crate::platform::trim_sep(p)));
            rescan.into_iter().partition(known)
        };
        if !whole.is_empty() {
            full_pending = true;
        }
        if full_pending && last_full.is_none_or(|t| t.elapsed() >= FULL_COOLDOWN) && !progress.running.load(Ordering::Relaxed) {
            full_pending = false;
            last_full = Some(Instant::now());
            crate::applog::warn("file changes were missed; reading the drives again");
            CATCHING_UP.store(true, Ordering::Relaxed);
            ctx.request_repaint();
            crate::startup::refresh(&index, &progress, &roots, &ctx);
            CATCHING_UP.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        }
        if batch.is_empty() && folders.is_empty() {
            continue;
        }
        let mut idx = index.write();
        if !idx.ready {
            continue;
        }
        if lookup_epoch != idx.epoch {
            lookup = None;
            lookup_epoch = idx.epoch;
        }
        let lk = lookup.get_or_insert_with(|| build_lookup(&idx));
        if !folders.is_empty() {
            CATCHING_UP.store(true, Ordering::Relaxed);
            ctx.request_repaint();
            for f in &folders {
                crate::applog::warn(format!("file changes were missed under {f}; reading it again"));
                refresh_folder(&mut idx, lk, f);
            }
            CATCHING_UP.store(false, Ordering::Relaxed);
        }
        apply(&mut idx, lk, batch);
        idx.generation += 1;
        drop(idx);
        ctx.request_repaint();
    }
}

/// Read these folders again from disk (changes found in the NTFS journal at start).
pub fn refresh_folders(index: &Arc<RwLock<Index>>, folders: &[String]) {
    let mut idx = index.write();
    let mut lookup = build_lookup(&idx);
    for f in folders {
        refresh_folder(&mut idx, &mut lookup, f);
    }
    idx.generation += 1;
}

/// Read one folder again from disk: drop what the index holds under it and add what is there now.
fn refresh_folder(idx: &mut Index, lookup: &mut HashMap<Box<str>, u32>, path: &str) {
    let path = crate::platform::trim_sep(path);
    let Some(&dir) = lookup.get(fold(path).as_str()) else { return };
    let Some(entry) = idx.dirs.get(dir as usize).map(|d| d.entry as usize).filter(|e| *e < idx.entries.len()) else { return };
    let pid = idx.entries[entry].dir;
    remove(idx, lookup, entry);
    if let Ok(md) = std::fs::symlink_metadata(path) {
        let (attrs, mtime, ctime) = meta_times(&md);
        add_new(idx, lookup, pid, path, md.is_dir(), md.len(), attrs, mtime, ctime);
    }
}

fn build_lookup(idx: &Index) -> HashMap<Box<str>, u32> {
    idx.dirs.iter().enumerate().filter(|(_, d)| !d.fold.is_empty()).map(|(i, d)| (d.fold.clone(), i as u32)).collect()
}

fn split(path: &str) -> Option<(&str, &str)> {
    let p = crate::platform::trim_sep(path);
    let i = p.rfind(crate::platform::SEP)?;
    let parent = if i == 0 { &p[..1] } else { &p[..i] };
    Some((parent, &p[i + 1..]))
}

fn apply(idx: &mut Index, lookup: &mut HashMap<Box<str>, u32>, batch: HashSet<String>) {
    // Parents first, so new folders exist before their contents.
    let mut paths: Vec<String> = batch.into_iter().collect();
    paths.sort_by_key(|p| p.len());
    let mut targets: HashMap<(u32, String), String> = HashMap::new();
    for p in &paths {
        let Some((parent, name)) = split(p) else { continue };
        if let Some(&pid) = lookup.get(fold(parent).as_str()) {
            targets.insert((pid, fold(name)), p.clone());
        }
    }
    if targets.is_empty() {
        return;
    }
    let parents: HashSet<u32> = targets.keys().map(|k| k.0).collect();
    let mut found: HashMap<(u32, String), usize> = HashMap::new();
    for (i, e) in idx.entries.iter().enumerate() {
        if !e.deleted && parents.contains(&e.dir) {
            let key = (e.dir, idx.fold(e).to_string());
            if targets.contains_key(&key) {
                found.insert(key, i);
            }
        }
    }
    let mut keys: Vec<(u32, String)> = targets.keys().cloned().collect();
    keys.sort_by_key(|k| targets[k].len());
    for key in keys {
        let path = &targets[&key];
        let existing = found.get(&key).copied();
        match std::fs::symlink_metadata(path) {
            Ok(md) => {
                let (attrs, mtime, ctime) = meta_times(&md);
                let is_dir = md.is_dir();
                if let Some(i) = existing {
                    let e = &mut idx.entries[i];
                    e.size = if is_dir { NO_SIZE } else { md.len() };
                    e.set_times(mtime, ctime);
                    e.attrs = attrs | if is_dir { ATTR_DIRECTORY } else { 0 };
                    if let Some((_, name)) = split(path) {
                        if idx.name(&idx.entries[i]) != name {
                            idx.rename(i, name);
                        }
                    }
                } else {
                    add_new(idx, lookup, key.0, path, is_dir, md.len(), attrs, mtime, ctime);
                }
            }
            Err(_) => {
                if let Some(i) = existing {
                    remove(idx, lookup, i);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_new(
    idx: &mut Index,
    lookup: &mut HashMap<Box<str>, u32>,
    pid: u32,
    path: &str,
    is_dir: bool,
    size: u64,
    attrs: u32,
    mtime: u64,
    ctime: u64,
) {
    let Some((_, name)) = split(path) else { return };
    let mut self_dir = crate::index::NONE;
    if is_dir {
        self_dir = idx.dirs.len() as u32;
        idx.set_dir(self_dir, path.to_string());
        lookup.insert(fold(path).into_boxed_str(), self_dir);
    }
    let size = if is_dir { NO_SIZE } else { size };
    let attrs = attrs | if is_dir { ATTR_DIRECTORY } else { 0 };
    let e = Entry::new(&mut idx.names, name, pid, self_dir, size, mtime, ctime, attrs);
    idx.entries.push(e);
    bump_children(idx, pid, 1);
    if is_dir {
        let entry = idx.entries.len() as u32 - 1;
        idx.dirs[self_dir as usize].entry = entry;
        // A folder moved in from elsewhere arrives with its contents.
        let counter = Counter(AtomicU32::new(idx.dirs.len() as u32));
        let progress = Progress::default();
        let mut stack = vec![(path.to_string(), self_dir)];
        let mut local = Local::default();
        while let Some((p, id)) = stack.pop() {
            stack.extend(read_one(&p, id, &mut local, &counter, &progress));
            local.dirs.push((id, p));
            if local.entries.len() > 200_000 {
                break;
            }
        }
        local.dirs.retain(|(id, _)| *id != self_dir);
        for (id, p) in &local.dirs {
            lookup.insert(fold(p).into_boxed_str(), *id);
        }
        let start = idx.entries.len();
        local.move_into(idx);
        for i in start..idx.entries.len() {
            let sd = idx.entries[i].self_dir;
            if sd != crate::index::NONE && (sd as usize) < idx.dirs.len() {
                idx.dirs[sd as usize].entry = i as u32;
            }
        }
        for i in start..idx.entries.len() {
            let d = idx.entries[i].dir;
            bump_children(idx, d, 1);
        }
    }
}

fn remove(idx: &mut Index, lookup: &mut HashMap<Box<str>, u32>, i: usize) {
    idx.entries[i].deleted = true;
    let pid = idx.entries[i].dir;
    bump_children(idx, pid, -1);
    let sd = idx.entries[i].self_dir;
    if sd == crate::index::NONE {
        return;
    }
    // Everything below a removed folder goes too.
    let prefix = format!("{}\\", idx.dirs[sd as usize].fold);
    let mut dead: HashSet<u32> = HashSet::new();
    dead.insert(sd);
    for (d, info) in idx.dirs.iter().enumerate() {
        if info.fold.starts_with(&prefix) {
            dead.insert(d as u32);
        }
    }
    for d in &dead {
        let key = idx.dirs[*d as usize].fold.clone();
        lookup.remove(&key);
    }
    for e in idx.entries.iter_mut() {
        if dead.contains(&e.dir) {
            e.deleted = true;
        }
    }
}

fn bump_children(idx: &mut Index, dir: u32, delta: i32) {
    if dir == crate::index::NONE {
        return;
    }
    let ent = idx.dirs.get(dir as usize).map(|d| d.entry).unwrap_or(crate::index::NONE);
    if let Some(e) = idx.entries.get_mut(ent as usize) {
        e.children = (e.children as i64 + delta as i64).max(0) as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::join;

    fn find<'a>(idx: &'a Index, name: &str) -> Option<&'a Entry> {
        idx.entries.iter().find(|e| !e.deleted && idx.name(e) == name)
    }

    #[test]
    fn splits_paths() {
        let p = join(&join("C:", "Users"), "ana");
        let (parent, name) = split(&p).unwrap();
        assert_eq!(name, "ana");
        assert_eq!(parent, join("C:", "Users"));
        #[cfg(not(windows))]
        assert_eq!(split("/usr"), Some(("/", "usr")));
    }

    #[test]
    fn dropped_events_ask_for_a_rescan() {
        let roots = vec![join("", "data").trim_start_matches(crate::platform::SEP).to_string()];
        let root = PathBuf::from(&roots[0]);
        // Windows: a change reported on the drive itself means its buffer overflowed.
        let ev = notify::Event::new(notify::EventKind::Any).add_path(root.join(""));
        assert_eq!(classify(Ok(ev), &roots), vec![Msg::Rescan(root.join(""))]);
        let file = root.join("a.txt");
        let ev = notify::Event::new(notify::EventKind::Any).add_path(file.clone());
        assert_eq!(classify(Ok(ev), &roots), vec![Msg::Changed(file)]);
        let ev = notify::Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan);
        assert_eq!(classify(Ok(ev), &roots), vec![Msg::Rescan(root.clone())]);
        assert_eq!(classify(Err(notify::Error::generic("boom")), &roots), vec![Msg::Rescan(root)]);
    }

    #[test]
    fn a_missed_folder_is_read_again() {
        let root = crate::scan::tests::temp_tree("watch-rescan");
        let shared = crate::scan::tests::scan_tree(&root);
        let mut idx = shared.write();
        let mut lookup = build_lookup(&idx);
        let docs = root.join("Docs");
        // Changes the watcher never reported.
        std::fs::write(docs.join("missed.txt"), b"abc").unwrap();
        std::fs::remove_dir_all(docs.join("Old")).unwrap();
        refresh_folder(&mut idx, &mut lookup, &docs.to_string_lossy());
        assert_eq!(find(&idx, "missed.txt").map(|e| e.size), Some(3));
        assert!(find(&idx, "Old").is_none());
        assert!(find(&idx, "report.docx").is_some());
        assert_eq!(idx.entries.iter().filter(|e| !e.deleted && idx.name(e) == "Docs").count(), 1);
        drop(idx);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn applies_adds_changes_renames_and_removals() {
        let root = crate::scan::tests::temp_tree("watch");
        let shared = crate::scan::tests::scan_tree(&root);
        let mut idx = shared.write();
        let mut lookup = build_lookup(&idx);
        let docs = root.join("Docs");
        // A new file, a changed file, a removed folder, and a rename (old gone, new there).
        std::fs::write(docs.join("new.txt"), b"12345678").unwrap();
        std::fs::write(docs.join("report.docx"), b"hello world").unwrap();
        std::fs::remove_dir_all(docs.join("Old")).unwrap();
        std::fs::rename(root.join("Thumbs.db"), root.join("thumbs-renamed.db")).unwrap();
        let s = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
        let batch: HashSet<String> = [
            s(docs.join("new.txt")),
            s(docs.join("report.docx")),
            s(docs.join("Old")),
            s(root.join("Thumbs.db")),
            s(root.join("thumbs-renamed.db")),
        ]
        .into_iter()
        .collect();
        apply(&mut idx, &mut lookup, batch);
        assert_eq!(find(&idx, "new.txt").map(|e| e.size), Some(8));
        assert_eq!(find(&idx, "report.docx").map(|e| e.size), Some(11));
        assert!(find(&idx, "Old").is_none());
        assert!(find(&idx, "Thumbs.db").is_none());
        assert!(find(&idx, "thumbs-renamed.db").is_some());
        drop(idx);
        let _ = std::fs::remove_dir_all(&root);
    }
}
