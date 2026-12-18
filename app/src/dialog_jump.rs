//! Jump an Open or Save dialog to a folder: when the launcher hotkey is pressed while a standard
//! Windows file dialog is in front, Enter on a result puts that result's folder in the dialog's
//! file name box and confirms it, which makes the dialog go to the folder. Only a folder is ever
//! sent, so a Save dialog never overwrites a file this way.

use std::sync::atomic::{AtomicIsize, Ordering};

static TARGET: AtomicIsize = AtomicIsize::new(0);

/// Remember the window in front if it is a file dialog (call when the launcher opens).
pub fn remember_foreground() {
    TARGET.store(find_dialog().unwrap_or(0), Ordering::Relaxed);
}

/// A file dialog was in front when the launcher opened.
pub fn active() -> bool {
    TARGET.load(Ordering::Relaxed) != 0
}

pub fn forget() {
    TARGET.store(0, Ordering::Relaxed);
}

/// The folder to send for a result: the folder itself, or the one a file is in.
pub fn folder_for(path: &str, is_dir: bool) -> String {
    if is_dir {
        return path.to_string();
    }
    std::path::Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(windows)]
const FILE_NAME_COMBO: i32 = 1148; // cmb13 in the Vista-style and classic dialogs
#[cfg(windows)]
const FILE_NAME_EDIT: i32 = 1152; // edt1 in older dialogs

#[cfg(windows)]
fn find_dialog() -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetDlgItem, GetForegroundWindow};
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return None;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32);
        if String::from_utf16_lossy(&class[..n.max(0) as usize]) != "#32770" {
            return None;
        }
        let has_name_box = !GetDlgItem(w, FILE_NAME_COMBO).is_null() || !GetDlgItem(w, FILE_NAME_EDIT).is_null();
        has_name_box.then_some(w as isize)
    }
}

#[cfg(not(windows))]
fn find_dialog() -> Option<isize> {
    None
}

/// Send the dialog to `folder`. False if the dialog has gone.
#[cfg(windows)]
pub fn jump(folder: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetDlgItem, IsWindow, SendMessageW, SetForegroundWindow, BN_CLICKED, IDOK, WM_COMMAND, WM_SETTEXT,
    };
    let dlg = TARGET.swap(0, Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
    if dlg.is_null() || folder.is_empty() {
        return false;
    }
    unsafe {
        if IsWindow(dlg) == 0 {
            return false;
        }
        let combo = GetDlgItem(dlg, FILE_NAME_COMBO);
        let edit = if combo.is_null() {
            GetDlgItem(dlg, FILE_NAME_EDIT)
        } else {
            let class: Vec<u16> = "Edit".encode_utf16().chain([0]).collect();
            let inner = FindWindowExW(combo, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
            if inner.is_null() {
                combo
            } else {
                inner
            }
        };
        if edit.is_null() {
            return false;
        }
        let text: Vec<u16> = folder.encode_utf16().chain([0]).collect();
        SetForegroundWindow(dlg);
        SendMessageW(edit, WM_SETTEXT, 0, text.as_ptr() as isize);
        let ok = GetDlgItem(dlg, IDOK);
        SendMessageW(dlg, WM_COMMAND, ((BN_CLICKED as usize) << 16) | IDOK as usize, ok as isize);
        true
    }
}

#[cfg(not(windows))]
pub fn jump(_folder: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_sends_its_folder() {
        assert_eq!(folder_for("/home/u/report.pdf", false), "/home/u");
        assert_eq!(folder_for("/home/u/Reports", true), "/home/u/Reports");
    }
}
