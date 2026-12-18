//! Recent searches, newest first.
//!
//! How history is kept is a setting (`Mode`), and the DisableHistory policy forces it off.

const MAX: usize = 30;

/// How search history is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Kept between runs in history.txt.
    #[default]
    Keep,
    /// Kept while QuickFind runs, never written to disk, forgotten on exit.
    Session,
    /// Not kept at all.
    Off,
}

impl Mode {
    pub fn from_setting(v: &str) -> Mode {
        match v {
            "session" => Mode::Session,
            "off" => Mode::Off,
            _ => Mode::Keep,
        }
    }
    pub fn as_setting(self) -> &'static str {
        match self {
            Mode::Keep => "keep",
            Mode::Session => "session",
            Mode::Off => "off",
        }
    }
    /// The mode in force: an administrator's DisableHistory policy wins over the user's choice.
    pub fn effective(self) -> Mode {
        if crate::policy::get_bool("DisableHistory") == Some(true) {
            Mode::Off
        } else {
            self
        }
    }
}

fn file() -> std::path::PathBuf {
    crate::index::cache_path().with_file_name("history.txt")
}

pub fn load(mode: Mode) -> Vec<String> {
    if mode.effective() != Mode::Keep {
        forget_file();
        return Vec::new();
    }
    std::fs::read_to_string(file()).map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default()
}

pub fn push(list: &mut Vec<String>, query: &str, mode: Mode) {
    let mode = mode.effective();
    let q = query.trim();
    if mode == Mode::Off || q.is_empty() || q.len() > 300 {
        return;
    }
    list.retain(|x| x != q);
    list.insert(0, q.to_string());
    list.truncate(MAX);
    if mode == Mode::Keep {
        save(list);
    }
}

pub fn save(list: &[String]) {
    if let Some(p) = file().parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(file(), list.join("\n"));
}

/// Delete history.txt (when history is turned off or kept for the session only).
pub fn forget_file() {
    let _ = std::fs::remove_file(file());
}

/// Earlier searches that continue what is being typed: those starting with it first, then
/// those containing it; never the text itself. Case is ignored.
pub fn suggestions<'a>(list: &'a [String], typed: &str, limit: usize) -> Vec<&'a str> {
    let t = typed.trim().to_lowercase();
    if t.is_empty() {
        return Vec::new();
    }
    let lower: Vec<String> = list.iter().map(|h| h.to_lowercase()).collect();
    let mut out: Vec<&str> = Vec::new();
    for pass in 0..2 {
        for (h, l) in list.iter().zip(&lower) {
            if out.len() >= limit {
                return out;
            }
            let hit = if pass == 0 { l.starts_with(&t) } else { !l.starts_with(&t) && l.contains(&t) };
            if hit && *l != t {
                out.push(h);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_prefer_prefix_matches() {
        let list: Vec<String> = ["report 2024", "old report", "Report", "photos"].iter().map(|s| s.to_string()).collect();
        assert_eq!(suggestions(&list, "rep", 5), vec!["report 2024", "Report", "old report"]);
        assert_eq!(suggestions(&list, "report", 5), vec!["report 2024", "old report"]);
        assert!(suggestions(&list, "  ", 5).is_empty());
        assert_eq!(suggestions(&list, "o", 1).len(), 1);
    }

    #[test]
    fn modes_round_trip() {
        for m in [Mode::Keep, Mode::Session, Mode::Off] {
            assert_eq!(Mode::from_setting(m.as_setting()), m);
        }
        assert_eq!(Mode::from_setting("anything"), Mode::Keep);
    }
}
