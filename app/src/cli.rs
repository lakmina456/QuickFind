//! Command-line search: `QuickFind.exe --query "text" [--json]` prints results from the saved index
//! and exits, without opening a window. For scripts, admins and other tools.

use crate::search::SortKey;
use std::io::Write;

pub const USAGE: &str = "\
QuickFind command-line search (uses the index saved by the last run of QuickFind)

  QuickFind.exe --query <text> [options]

  --json              JSON output (otherwise one full path per line)
  --limit <n>         at most n results (default 1000, 0 = all)
  --sort <key>        name, path, size, ext, modified or created (default name)
  --desc              largest, newest or Z first
  --in <folder>       only results under this drive or folder
  --case --word --path --regex --accents   search options, as in the window

Exit code: 0 results found, 1 no results, 2 error.
Output from a windowed program can appear after the prompt; pipe it (| more) or redirect it (> out.txt).";

pub struct Args {
    pub query: String,
    pub json: bool,
    pub limit: usize,
    pub sort: SortKey,
    pub ascending: bool,
    pub root: Option<String>,
    pub opts: crate::query::Options,
}

/// Parse the arguments after `--query`. Err holds a message for the user.
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        query: String::new(),
        json: false,
        limit: 1000,
        sort: SortKey::Name,
        ascending: true,
        root: None,
        opts: crate::query::Options::default(),
    };
    let mut seen_query = false;
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].to_ascii_lowercase();
        let mut value = || -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--query" | "-q" => {
                a.query = value()?;
                seen_query = true;
            }
            "--json" => a.json = true,
            "--limit" => a.limit = value()?.parse().map_err(|_| "--limit needs a number".to_string())?,
            "--sort" => {
                a.sort = match value()?.to_ascii_lowercase().as_str() {
                    "name" => SortKey::Name,
                    "path" => SortKey::Path,
                    "size" => SortKey::Size,
                    "ext" | "extension" => SortKey::Extension,
                    "modified" | "date" => SortKey::Modified,
                    "created" => SortKey::Created,
                    other => return Err(format!("unknown sort key {other:?}")),
                }
            }
            "--desc" => a.ascending = false,
            "--in" => a.root = Some(crate::platform::trim_sep(&value()?).to_lowercase()),
            "--case" => a.opts.case = true,
            "--word" => a.opts.whole_word = true,
            "--path" => a.opts.path = true,
            "--regex" => a.opts.regex = true,
            "--accents" => a.opts.diacritics = true,
            other => return Err(format!("unknown option {other:?}")),
        }
        i += 1;
    }
    if !seen_query {
        return Err("--query is missing".into());
    }
    Ok(a)
}

/// Run a command-line search and return the process exit code.
pub fn main(args: &[String]) -> i32 {
    attach_console();
    let out = std::io::stdout();
    let mut out = out.lock();
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{e}\n\n{USAGE}");
            return 2;
        }
    };
    let path = crate::index::cache_path();
    let saved = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let idx = match crate::index::load_from(&path) {
        Ok(i) => i,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "No usable index at {} ({e}). Start QuickFind once to build it.", path.display());
            return 2;
        }
    };
    let order = crate::search::name_order(&idx);
    let mut ids = match crate::search::run(&idx, &order, &a.query, &a.opts, a.sort, a.ascending, a.root.as_deref()) {
        Ok(ids) => ids,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "Search error: {e}");
            return 2;
        }
    };
    let total = ids.len();
    if a.limit > 0 {
        ids.truncate(a.limit);
    }
    if a.json {
        let iso = |ft: u64| {
            if ft == 0 {
                return serde_json::Value::Null;
            }
            chrono::DateTime::from_timestamp(crate::dates::filetime_to_unix(ft), 0)
                .map(|t| serde_json::Value::String(t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)))
                .unwrap_or(serde_json::Value::Null)
        };
        let results: Vec<serde_json::Value> = ids
            .iter()
            .map(|&id| {
                let e = &idx.entries[id as usize];
                serde_json::json!({
                    "path": idx.full_path(e),
                    "name": idx.name(e),
                    "folder": e.is_dir(),
                    "size": if e.is_dir() { serde_json::Value::Null } else { e.size.into() },
                    "modified": iso(e.mtime()),
                    "created": iso(e.ctime()),
                    "attributes": e.attrs,
                })
            })
            .collect();
        let doc = serde_json::json!({
            "query": a.query,
            "total": total,
            "returned": results.len(),
            "index_saved": saved.map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            "results": results,
        });
        let _ = writeln!(out, "{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
    } else {
        for &id in &ids {
            if writeln!(out, "{}", idx.full_path(&idx.entries[id as usize])).is_err() {
                break; // the reader went away (for example `| more` was closed)
            }
        }
    }
    let _ = out.flush();
    if total == 0 {
        1
    } else {
        0
    }
}

/// `--help`: print the command-line search usage and exit.
pub fn help() -> ! {
    attach_console();
    println!("{USAGE}");
    std::process::exit(0);
}

/// A windowed program has no console. Use the parent's (cmd, PowerShell) when output is not redirected.
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_WRITE, OPEN_EXISTING};
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        };
        let redirected = |which| {
            let h = GetStdHandle(which);
            !h.is_null() && h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
        };
        if redirected(STD_OUTPUT_HANDLE) && redirected(STD_ERROR_HANDLE) {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        let name: Vec<u16> = "CONOUT$".encode_utf16().chain([0]).collect();
        let h = CreateFileW(
            name.as_ptr(),
            0x4000_0000, /* GENERIC_WRITE */
            FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            if !redirected(STD_OUTPUT_HANDLE) {
                SetStdHandle(STD_OUTPUT_HANDLE, h);
            }
            if !redirected(STD_ERROR_HANDLE) {
                SetStdHandle(STD_ERROR_HANDLE, h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        std::iter::once("QuickFind.exe").chain(v.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn parses_options() {
        let a = parse(&args(&["--query", "report ext:pdf", "--json", "--limit", "5", "--sort", "size", "--desc", "--in", "C:\\Users\\"]))
            .unwrap();
        assert_eq!(a.query, "report ext:pdf");
        assert!(a.json && !a.ascending);
        assert_eq!(a.limit, 5);
        assert_eq!(a.sort, SortKey::Size);
        assert_eq!(a.root.as_deref(), Some("c:\\users"));
    }

    #[test]
    fn searches_an_index() {
        let idx = crate::index::tests::sample();
        let order = crate::search::name_order(&idx);
        let opts = crate::query::Options::default();
        let hits = crate::search::run(&idx, &order, "report", &opts, SortKey::Name, true, None).unwrap();
        assert_eq!(hits.len(), 1);
        let native = crate::index::tests::native;
        assert_eq!(idx.full_path(&idx.entries[hits[0] as usize]), native("C:\\Docs\\Café report.docx"));
        let docs = native("c:\\docs");
        assert_eq!(crate::search::run(&idx, &order, "report", &opts, SortKey::Name, true, Some(&docs)).unwrap().len(), 1);
        let other = native("d:\\other");
        assert!(crate::search::run(&idx, &order, "report", &opts, SortKey::Name, true, Some(&other)).unwrap().is_empty());
        assert!(crate::search::run(&idx, &order, "regex:(", &opts, SortKey::Name, true, None).is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&args(&["--json"])).is_err());
        assert!(parse(&args(&["--query"])).is_err());
        assert!(parse(&args(&["--query", "x", "--sort", "colour"])).is_err());
        assert!(parse(&args(&["--query", "x", "--frobnicate"])).is_err());
    }
}
