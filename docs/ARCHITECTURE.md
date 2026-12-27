# Architecture

QuickFind is one Rust program (`app/`). It keeps a compact list of every file and folder name on the chosen drives in memory, saves that list to disk, keeps it current with a file-system watcher, and searches it on a background thread while the window stays responsive.

## How the parts fit

```
 start ──► startup.rs ──► index.rs (load index.bin, check SHA-256)
                │                 │ damaged or missing
                │                 ▼
                │             scan.rs (parallel walk of the drives)
                ▼
            watch.rs ◄──── notify events, applied in batches
                │
                ▼
   ui.rs ──► search.rs ──► query.rs / query_match.rs
     │           (background thread, results as row numbers)
     ├─ table.rs, ui_bar.rs, ui_side.rs, ui_inspector.rs, ui_panels.rs, ui_menus.rs
     ├─ actions.rs + undo.rs (open, rename, move, copy, delete, zip)
     ├─ tray.rs + hotkey.rs (tray icon, global hotkey)
     └─ update.rs (release check, verified download)

 QuickFind.exe --query ... ──► cli.rs (no window; reads index.bin and prints)
```

## Modules

| Area | Files | What they do |
|---|---|---|
| Index | `index.rs` | The in-memory list (names, parents, sizes, times, attributes) and the `index.bin` format (`QFIX0002`, SHA-256 trailer). A damaged file is moved to `index.bad` and rebuilt. |
| Building | `scan.rs`, `startup.rs` | Walks the drives with several threads; decides on start-up whether to load the saved list or rebuild it. |
| Keeping current | `watch.rs` | Applies file-system changes in batches and saves the list now and then. |
| Searching | `query.rs`, `query_match.rs`, `search.rs`, `filters.rs`, `dates.rs` | Parses the search language, matches entries, sorts, and runs on a background thread. Panics are caught so one bad search cannot stop later ones. |
| Window | `ui*.rs`, `table.rs`, `widgets.rs`, `theme.rs`, `icons.rs`, `preview.rs`, `help.rs` | The egui window: tabs, results table, side bar, inspector, menus, options, welcome page. |
| File actions | `actions.rs`, `undo.rs` | Open, reveal, copy path, rename, batch rename, move, copy, recycle, zip; one level of undo for renames and moves. |
| Saved state | `settings.rs`, `history.rs`, `bookmarks.rs` | `settings.txt`, search history (keep, this session only, or off), saved searches with pinning and JSON import/export. |
| Platform layer | `platform/mod.rs`, `platform/windows.rs`, `platform/unix.rs` | Everything that differs by system: index roots (drive letters, or `/` with virtual and removable mounts skipped), the data folder, the path separator, opening and revealing files. Each system's module has the same functions. |
| Windows integration | `tray.rs`, `hotkey.rs`, `locale.rs`, `sysinfo.rs`, `taskbar.rs` | Tray icon, global hotkey, regional date formats, taskbar progress while scanning. |
| Enterprise | `policy.rs`, `applog.rs`, `eventlog.rs` | Group Policy values under `HKLM\SOFTWARE\Policies\QuickFind`, rotating log files, crash reports, Windows event log entries. |
| Updates | `update.rs` | Daily check against GitHub Releases, download checked against the published SHA-256. |
| Command line | `cli.rs` | `--query` searches the saved list and prints text or JSON, with exit codes 0, 1 and 2. |

## Threads

- **Window thread:** egui; never waits on disk or search.
- **Search thread:** one at a time; a newer query cancels the older one.
- **Scan workers:** a rayon pool during a rebuild.
- **Watcher:** receives `notify` events and applies them under a write lock. When Windows drops events (its change buffer overflows, reported as a change to the drive itself) or the watcher reports an error, the affected folder is read again; a whole drive is read again at most once every five minutes. The status bar shows "Index catching up" meanwhile.
- **Tray thread:** a hidden message window for the tray icon and hotkey.
- **Update and file-action threads:** short-lived.

Shared state uses `parking_lot` locks. The index sits behind an `RwLock`; searches take read locks.

## Where data lives

See [DATA.md](DATA.md) for every file and registry key, and [SECURITY.md](SECURITY.md) for the threat model.

## Builds

- `cargo build --release` on Windows (GNU toolchain pinned in `rust-toolchain.toml`).
- CI (`.github/workflows/ci.yml`) runs format, clippy, tests and `cargo deny` on Windows and Linux.
- Releases (`release.yml`) build the exe, zip and installer, sign them when signing secrets are set, add an SBOM and checksums. The Linux and macOS jobs wait for the Windows job so the published release always has the files the in-app updater downloads.

## Starting from the change journal

`usn.rs` keeps each NTFS drive's journal number and position from the save before last in `journal.txt`. At start, when the volume can be opened (administrator rights), the journal is read from that point, the folders that changed are looked up by file number, and only those folders are read again (`watch::refresh_folders`). A reset journal, a position the journal has already dropped, a change at the top of a drive, more than 20,000 changed folders or any error falls back to the full walk.
