//! The platform layer: everything that differs between Windows, macOS and Linux.
//!
//! Each system has one module (`windows.rs`, `unix.rs`) with the same functions:
//! `roots`, `data_base`, `open`, `open_as_admin` and `open_path`. The rest of the
//! app calls them through this module and never matches on the system itself.
//! Number formatting in the user's regional format also lives here.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod unix;
#[cfg(not(windows))]
pub use unix::*;

/// The folder separator used in index paths: `\` on Windows, `/` elsewhere.
#[cfg(windows)]
pub const SEP: char = '\\';
#[cfg(not(windows))]
pub const SEP: char = '/';

/// True for a character that separates folders in a path the user typed.
/// Both kinds are accepted everywhere, so `C:/Users` works on Windows.
pub fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Trim trailing separators, but keep a lone root such as `/`.
pub fn trim_sep(s: &str) -> &str {
    let t = s.trim_end_matches(is_sep);
    if t.is_empty() && !s.is_empty() {
        &s[..1]
    } else {
        t
    }
}

/// Where QuickFind keeps its index, settings, history and logs for this user.
pub fn data_dir() -> std::path::PathBuf {
    data_base().unwrap_or_else(std::env::temp_dir).join(APP_DIR)
}

/// Trim memory a moment after the window hides (once it has stopped drawing).
pub fn trim_soon() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(3));
        trim_working_set();
    });
}

pub fn thousands(n: u64) -> String {
    crate::locale::thousands(n)
}

/// Size column text: KB rounded up.
pub fn size_text(size: u64, is_dir: bool) -> String {
    if size == crate::index::NO_SIZE {
        return String::new();
    }
    if is_dir && size == 0 {
        return "0 KB".into();
    }
    human_size(size)
}

/// "12.4 MB" style size for the preview pane and status bar.
pub fn human_size(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64;
    let mut u = 0;
    loop {
        v /= 1024.0;
        if v < 1024.0 || u == UNITS.len() - 1 {
            break;
        }
        u += 1;
    }
    let num = if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    format!("{} {}", crate::locale::decimal(&num), UNITS[u])
}

pub fn attrib_text(a: u32) -> String {
    let mut s = String::new();
    for (bit, c) in [(0x1, 'R'), (0x2, 'H'), (0x4, 'S'), (0x10, 'D'), (0x20, 'A'), (0x800, 'C'), (0x4000, 'E')] {
        if a & bit != 0 {
            s.push(c);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_separators() {
        assert_eq!(trim_sep("C:\\Users\\"), "C:\\Users");
        assert_eq!(trim_sep("/home/a/"), "/home/a");
        assert_eq!(trim_sep("/"), "/");
        assert_eq!(trim_sep(""), "");
        assert!(is_sep('/') && is_sep('\\') && !is_sep(':'));
    }

    #[test]
    fn data_dir_is_named_for_the_app() {
        assert!(data_dir().to_string_lossy().to_lowercase().ends_with("quickfind"));
    }
}
