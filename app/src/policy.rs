//! Settings set by IT. On Windows they are read from
//! HKLM\Software\Policies\QuickFind, then HKCU\Software\Policies\QuickFind
//! (machine policy wins), as written by Group Policy (see admx/) or Intune.
//! On Linux and macOS they come from /etc/quickfind/policy.json
//! (`{"DisableUpdates": true, "Hotkey": "Ctrl+Alt+F"}`).
//!
//! A value set by policy overrides the user's setting and is shown locked in
//! Options. Names are listed in `NAMES` and documented in docs/admin-guide.md.

#![allow(dead_code)] // wired into settings as each item lands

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

#[cfg(windows)]
fn read(name: &str) -> Option<RegValue> {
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
fn read(name: &str) -> Option<RegValue> {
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

#[cfg(test)]
mod tests {
    #[test]
    fn bools() {
        assert_eq!(super::parse_bool(" Yes "), Some(true));
        assert_eq!(super::parse_bool("0"), Some(false));
        assert_eq!(super::parse_bool("maybe"), None);
    }
}
