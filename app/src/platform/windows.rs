//! Windows: drive letters, %LOCALAPPDATA%, ShellExecute and Explorer.

use std::path::PathBuf;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const APP_DIR: &str = "QuickFind";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Drives to index, such as "C:". Removable and network drives only when `extra` is set.
pub fn roots(extra: bool) -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = wide(&format!("{letter}:\\"));
        // DRIVE_REMOVABLE = 2, DRIVE_FIXED = 3, DRIVE_REMOTE = 4
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        if kind == 3 || (extra && (kind == 2 || kind == 4)) {
            out.push(format!("{letter}:"));
        }
    }
    out
}

/// Junctions are already listed but not followed; nothing else is skipped.
pub fn skip_dir(_path: &str) -> bool {
    false
}

/// The per-user folder that holds QuickFind's own folder.
pub fn data_base() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn shell(verb: &str, path: &str) {
    let op = wide(verb);
    let target = if path.ends_with(':') { format!("{path}\\") } else { path.to_string() };
    let file = wide(&target);
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

pub fn open(path: &str) {
    shell("open", path);
}

/// Open with the "runas" verb, so Windows asks for administrator rights.
pub fn open_as_admin(path: &str) {
    shell("runas", path);
}

/// Show the item selected in its folder.
pub fn open_path(path: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}
