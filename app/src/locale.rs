//! The user's regional formats: short date, short time, digit grouping and
//! decimal separator. On Windows these come from the user's locale settings
//! (Settings > Time & language > Region), read once at start; elsewhere a
//! neutral default is used. A `date_format` setting can override the date.

use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Formats {
    /// chrono strftime pattern for a date and time, e.g. "%d/%m/%Y %H:%M".
    pub datetime: String,
    pub thousands_sep: String,
    pub decimal_sep: String,
    /// Group sizes from the right, last one repeats; empty means no grouping.
    pub grouping: Vec<usize>,
}

impl Default for Formats {
    fn default() -> Self {
        Formats {
            datetime: "%d/%m/%Y %H:%M".into(),
            thousands_sep: ",".into(),
            decimal_sep: ".".into(),
            grouping: vec![3],
        }
    }
}

static FORMATS: OnceLock<Formats> = OnceLock::new();
static OVERRIDE: OnceLock<String> = OnceLock::new();

/// Use a fixed strftime date pattern instead of the regional one (from settings).
/// Only the first call counts, so call it once at start.
pub fn set_date_override(pattern: &str) {
    let p = pattern.trim();
    if !p.is_empty() {
        let _ = OVERRIDE.set(p.to_string());
    }
}

pub fn formats() -> &'static Formats {
    FORMATS.get_or_init(|| {
        let mut f = system();
        if let Some(p) = OVERRIDE.get() {
            f.datetime = p.clone();
        }
        f
    })
}

#[cfg(windows)]
fn system() -> Formats {
    use windows_sys::Win32::Globalization::{
        GetLocaleInfoEx, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_SSHORTDATE, LOCALE_SSHORTTIME, LOCALE_STHOUSAND,
    };
    fn get(kind: u32) -> Option<String> {
        let mut buf = [0u16; 128];
        // A null locale name means the user's default locale.
        let n = unsafe { GetLocaleInfoEx(std::ptr::null(), kind, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 1 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..(n as usize - 1)]))
    }
    let d = Formats::default();
    let date = get(LOCALE_SSHORTDATE).map(|p| windows_pattern_to_strftime(&p));
    let time = get(LOCALE_SSHORTTIME).map(|p| windows_pattern_to_strftime(&p));
    let datetime = match (date, time) {
        (Some(a), Some(b)) => format!("{a} {b}"),
        _ => d.datetime.clone(),
    };
    Formats {
        datetime,
        thousands_sep: get(LOCALE_STHOUSAND).unwrap_or(d.thousands_sep),
        decimal_sep: get(LOCALE_SDECIMAL).unwrap_or(d.decimal_sep),
        grouping: get(LOCALE_SGROUPING).map(|g| parse_grouping(&g)).unwrap_or(d.grouping),
    }
}

#[cfg(not(windows))]
fn system() -> Formats {
    Formats::default()
}

/// Windows grouping string ("3;0", "3;2;0", "3") to group sizes.
/// A trailing 0 means the previous size repeats; without it, digits past the
/// listed groups are not grouped (we represent that by ending with 0).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_grouping(g: &str) -> Vec<usize> {
    let nums: Vec<usize> = g.split(';').filter_map(|p| p.trim().parse().ok()).collect();
    if nums.is_empty() || nums[0] == 0 {
        return Vec::new();
    }
    if nums.last() == Some(&0) {
        nums[..nums.len() - 1].to_vec()
    } else {
        let mut v = nums;
        v.push(usize::MAX); // no more grouping after the listed groups
        v
    }
}

/// Insert separators into a run of ASCII digits.
pub fn group_digits(digits: &str, sep: &str, grouping: &[usize]) -> String {
    if grouping.is_empty() || sep.is_empty() {
        return digits.to_string();
    }
    let chars: Vec<char> = digits.chars().collect();
    let mut groups: Vec<String> = Vec::new();
    let mut end = chars.len();
    let mut gi = 0;
    while end > 0 {
        let size = grouping[gi.min(grouping.len() - 1)];
        let start = end.saturating_sub(size);
        groups.push(chars[start..end].iter().collect());
        end = start;
        if gi + 1 < grouping.len() {
            gi += 1;
        }
    }
    groups.reverse();
    groups.join(sep)
}

/// Convert a Windows date/time picture (dd/MM/yyyy, h:mm tt ...) to strftime.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_pattern_to_strftime(p: &str) -> String {
    let chars: Vec<char> = p.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // Quoted literal text; '' is a single quote.
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if i + 1 < chars.len() && chars[i + 1] == '\'' {
                        out.push('\'');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                push_literal(&mut out, chars[i]);
                i += 1;
            }
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let tok = match (c, n) {
            ('d', 1) => "%-d",
            ('d', 2) => "%d",
            ('d', 3) => "%a",
            ('d', _) => "%A",
            ('M', 1) => "%-m",
            ('M', 2) => "%m",
            ('M', 3) => "%b",
            ('M', _) => "%B",
            ('y', 1) | ('y', 2) => "%y",
            ('y', _) => "%Y",
            ('h', 1) => "%-I",
            ('h', _) => "%I",
            ('H', 1) => "%-H",
            ('H', _) => "%H",
            ('m', 1) => "%-M",
            ('m', _) => "%M",
            ('s', 1) => "%-S",
            ('s', _) => "%S",
            ('t', _) => "%p",
            ('g', _) => "", // era: not shown
            _ => {
                for _ in 0..n {
                    push_literal(&mut out, c);
                }
                i += n;
                continue;
            }
        };
        out.push_str(tok);
        i += n;
    }
    out.trim().to_string()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn push_literal(out: &mut String, c: char) {
    if c == '%' {
        out.push_str("%%");
    } else {
        out.push(c);
    }
}

/// Whole number with the user's digit grouping.
pub fn thousands(n: u64) -> String {
    let f = formats();
    group_digits(&n.to_string(), &f.thousands_sep, &f.grouping)
}

/// A decimal number (already rounded text such as "12.4") with the user's separator.
pub fn decimal(text: &str) -> String {
    let f = formats();
    if f.decimal_sep == "." {
        text.to_string()
    } else {
        text.replacen('.', &f.decimal_sep, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert_eq!(windows_pattern_to_strftime("dd/MM/yyyy"), "%d/%m/%Y");
        assert_eq!(windows_pattern_to_strftime("M/d/yyyy"), "%-m/%-d/%Y");
        assert_eq!(windows_pattern_to_strftime("h:mm tt"), "%-I:%M %p");
        assert_eq!(windows_pattern_to_strftime("HH:mm"), "%H:%M");
        assert_eq!(windows_pattern_to_strftime("yyyy-MM-dd"), "%Y-%m-%d");
        assert_eq!(windows_pattern_to_strftime("dd.MM.yy"), "%d.%m.%y");
        assert_eq!(windows_pattern_to_strftime("d 'de' MMMM"), "%-d de %B");
        assert_eq!(windows_pattern_to_strftime("100%"), "100%%");
    }

    #[test]
    fn grouping() {
        assert_eq!(parse_grouping("3;0"), vec![3]);
        assert_eq!(parse_grouping("3;2;0"), vec![3, 2]);
        assert_eq!(group_digits("1234567", ",", &[3]), "1,234,567");
        assert_eq!(group_digits("1234567", ",", &[3, 2]), "12,34,567");
        assert_eq!(group_digits("123", ",", &[3]), "123");
        assert_eq!(group_digits("1234567", ".", &parse_grouping("3")), "1234.567");
        assert_eq!(group_digits("1234567", " ", &[]), "1234567");
    }
}
