//! Settings set by IT. On Windows they are read from
//! HKLM\Software\Policies\QuickFind, then HKCU\Software\Policies\QuickFind
//! (machine policy wins), as written by Group Policy (see admx/) or Intune.
//! On Linux and macOS they come from /etc/quickfind/policy.json
//! (`{"DisableUpdates": true, "Hotkey": "Ctrl+Alt+F"}`).
//!
//! A value set by policy overrides the user's setting and is shown locked in
//! Options. Names are listed in `NAMES` and documented in docs/admin-guide.md;
//! the Group Policy templates are in admx/.
//!
//! Values are read once at start (and again from Options' "Reload policy"), so the
//! window never touches the registry while drawing.

use parking_lot::RwLock;
use std::collections::HashMap;

/// Every policy value QuickFind reads, with what it does (for Options and docs).
pub const NAMES: &[(&str, &str)] = &[
    ("DisableUpdates", "1 turns off update checks and in-app updates"),
    ("UpdateFeedUrl", "Address of an internal update feed (same JSON as GitHub's latest-release API)"),
    ("PinVersion", "Never offer a version other than this one"),
    ("DisableContentSearch", "1 turns off content: searches"),
    ("DisableHistory", "1 stops keeping search history"),
    ("Hotkey", "Global hotkey, e.g. Ctrl+Alt+Space; empty turns it off"),
    ("ExcludeFolders", "Folders left out of the index, separated by ;"),
    ("DrivesOff", "Drives left out of the index, e.g. D:;E:"),
    ("IncludeRemovable", "1 indexes USB and network drives, 0 never does"),
    ("StartWithWindows", "1 or 0 forces Start with Windows on or off"),
    ("DisableEventLog", "1 stops writing errors to the Application event log"),
    ("DisableTelemetry", "1 forces telemetry and crash upload off"),
    ("TelemetryEndpoint", "Address that receives opt-in telemetry and crash reports"),
    ("DisableCustomActions", "1 hides user-defined actions"),
];

static CACHE: RwLock<Option<HashMap<&'static str, RegValue>>> = RwLock::new(None);

/// Read every policy value again (at start, or when Options asks).
pub fn reload() {
    let map = NAMES.iter().filter_map(|(n, _)| read_source(n).map(|v| (*n, v))).collect();
    *CACHE.write() = Some(map);
}

fn read(name: &str) -> Option<RegValue> {
    if CACHE.read().is_none() {
        reload();
    }
    CACHE.read().as_ref().and_then(|m| m.get(name).cloned())
}

/// True when IT has set at least one QuickFind policy on this PC.
pub fn any_set() -> bool {
    if CACHE.read().is_none() {
        reload();
    }
    CACHE.read().as_ref().is_some_and(|m| !m.is_empty())
}

/// The note shown on a setting that policy controls.
pub fn note(name: &str) -> String {
    format!("Set by your organization (policy {name})")
}

#[cfg(windows)]
fn read_source(name: &str) -> Option<RegValue> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    let key: Vec<u16> = "Software\\Policies\\QuickFind".encode_utf16().chain([0]).collect();
    let val: Vec<u16> = name.encode_utf16().chain([0]).collect();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        unsafe {
            let mut dw: u32 = 0;
            let mut size = 4u32;
            if RegGetValueW(root, key.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut dw as *mut u32 as _, &mut size)
                == 0
            {
                return Some(RegValue::Num(dw));
            }
            let mut buf = vec![0u16; 2048];
            let mut size = (buf.len() * 2) as u32;
            if RegGetValueW(root, key.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut size) == 0 {
                let n = (size as usize / 2).saturating_sub(1);
                return Some(RegValue::Text(String::from_utf16_lossy(&buf[..n.min(buf.len())])));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn read_source(name: &str) -> Option<RegValue> {
    let text = std::fs::read_to_string("/etc/quickfind/policy.json").ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    match v.get(name)? {
        serde_json::Value::Bool(b) => Some(RegValue::Num(*b as u32)),
        serde_json::Value::Number(n) => n.as_u64().map(|n| RegValue::Num(n as u32)),
        serde_json::Value::String(s) => Some(RegValue::Text(s.clone())),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RegValue {
    Num(u32),
    Text(String),
}

pub fn get_bool(name: &str) -> Option<bool> {
    match read(name)? {
        RegValue::Num(n) => Some(n != 0),
        RegValue::Text(t) => parse_bool(&t),
    }
}

pub fn get_string(name: &str) -> Option<String> {
    match read(name)? {
        RegValue::Num(n) => Some(n.to_string()),
        RegValue::Text(t) => Some(t),
    }
}

pub fn parse_bool(t: &str) -> Option<bool> {
    match t.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// True when IT has set this policy value (so the matching setting is locked).
pub fn is_set(name: &str) -> bool {
    read(name).is_some()
}

fn as_bool(v: Option<RegValue>) -> Option<bool> {
    match v? {
        RegValue::Num(n) => Some(n != 0),
        RegValue::Text(t) => parse_bool(&t),
    }
}

/// Override the user's settings with whatever policy sets.
pub fn apply(s: &mut crate::settings::Settings) {
    apply_with(s, &read);
}

pub fn apply_with(s: &mut crate::settings::Settings, get: &dyn Fn(&str) -> Option<RegValue>) {
    if as_bool(get("DisableUpdates")) == Some(true) {
        s.update_check = false;
    }
    if as_bool(get("DisableContentSearch")) == Some(true) {
        s.content_search = false;
    }
    if as_bool(get("DisableHistory")) == Some(true) {
        s.history = crate::history::Mode::Off;
    }
    if let Some(v) = as_bool(get("IncludeRemovable")) {
        s.include_extra = v;
    }
    if as_bool(get("DisableTelemetry")) == Some(true) {
        s.telemetry = false;
        s.crash_upload = false;
    }
    if let Some(v) = get("Hotkey") {
        let keys = match v {
            RegValue::Text(t) => t.trim().to_string(),
            RegValue::Num(_) => String::new(),
        };
        s.hotkey = !keys.is_empty();
        if !keys.is_empty() {
            s.hotkey_keys = keys;
        }
    }
}

/// Put back the user's own values for settings that policy controls, so saving
/// never writes a policy value into settings.txt (it would outlive the policy).
pub fn restore_user_values(out: &mut crate::settings::Settings, user: &crate::settings::Settings) {
    let set = |n: &str| is_set(n);
    if set("DisableUpdates") {
        out.update_check = user.update_check;
    }
    if set("DisableContentSearch") {
        out.content_search = user.content_search;
    }
    if set("DisableHistory") {
        out.history = user.history;
    }
    if set("IncludeRemovable") {
        out.include_extra = user.include_extra;
    }
    if set("DisableTelemetry") {
        out.telemetry = user.telemetry;
        out.crash_upload = user.crash_upload;
    }
    if set("Hotkey") {
        out.hotkey = user.hotkey;
        out.hotkey_keys = user.hotkey_keys.clone();
    }
}

fn list(name: &str) -> Vec<String> {
    get_string(name).map(|t| split_list(&t)).unwrap_or_default()
}

pub fn split_list(t: &str) -> Vec<String> {
    t.split([';', '\n']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

/// Folders IT always leaves out of the index (on top of the user's own list).
pub fn exclude_folders() -> Vec<String> {
    list("ExcludeFolders")
}

/// Drives IT always leaves out of the index, such as "D:".
pub fn drives_off() -> Vec<String> {
    list("DrivesOff").into_iter().map(|d| d.trim_end_matches(crate::platform::is_sep).to_string()).collect()
}

/// Start with Windows as policy forces it, if it does.
pub fn start_with_windows() -> Option<bool> {
    get_bool("StartWithWindows")
}

/// Content search is turned off by policy.
pub fn content_search_off() -> bool {
    get_bool("DisableContentSearch") == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_values() {
        let mut s = crate::settings::Settings { content_search: true, ..Default::default() };
        let get = |n: &str| match n {
            "DisableUpdates" => Some(RegValue::Num(1)),
            "DisableContentSearch" => Some(RegValue::Text("true".into())),
            "IncludeRemovable" => Some(RegValue::Num(0)),
            "Hotkey" => Some(RegValue::Text("Ctrl+Alt+F".into())),
            _ => None,
        };
        apply_with(&mut s, &get);
        assert!(!s.update_check && !s.content_search && !s.include_extra && s.hotkey);
        assert_eq!(s.hotkey_keys, "Ctrl+Alt+F");
        let off = |n: &str| (n == "Hotkey").then(|| RegValue::Text(String::new()));
        apply_with(&mut s, &off);
        assert!(!s.hotkey);
        assert_eq!(split_list("D:; E: ;\nF:"), vec!["D:", "E:", "F:"]);
    }

    #[test]
    fn every_policy_is_in_the_templates() {
        let admx = include_str!("../../admx/QuickFind.admx");
        let adml = include_str!("../../admx/en-US/QuickFind.adml");
        for (name, _) in NAMES {
            assert!(admx.contains(&format!("name=\"{name}\"")), "{name} missing from QuickFind.admx");
            assert!(adml.contains(&format!("id=\"{name}_Help\"")), "{name} missing from QuickFind.adml");
        }
    }

    #[test]
    fn bools() {
        assert_eq!(super::parse_bool(" Yes "), Some(true));
        assert_eq!(super::parse_bool("0"), Some(false));
        assert_eq!(super::parse_bool("maybe"), None);
    }
}
