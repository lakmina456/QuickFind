//! Notification-area (tray) icon and the global hotkey (Ctrl+Alt+Space by
//! default, configurable), on one hidden message window.

use crate::hotkey::Hotkey;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Event {
    Show,
    /// The global hotkey was pressed (opens the launcher or the window, as set in Options).
    Hotkey,
    Exit,
}

/// The hotkey opens the compact launcher (Options > General); set from the settings.
pub static HOTKEY_LAUNCHER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[cfg_attr(not(windows), allow(dead_code))]
static CALLBACK: OnceLock<Box<dyn Fn(Event) + Send + Sync>> = OnceLock::new();
#[cfg_attr(not(windows), allow(dead_code))]
static HWND_SAVED: AtomicIsize = AtomicIsize::new(0);
static EXIT: AtomicBool = AtomicBool::new(false);
/// The hotkey wanted (None: off) and its label, e.g. "Ctrl+Alt+Space".
static DESIRED: Mutex<Option<(Hotkey, String)>> = Mutex::new(None);
/// Result of the last registration: Ok(label) or Err(message for the user).
static STATUS: Mutex<Option<Result<String, String>>> = Mutex::new(None);
static STATUS_SERIAL: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
const WM_REHOTKEY: u32 = 0x8000 + 3;
/// WM_APP + 4: quit for real (sent by the installer and uninstaller; "close" only hides to the tray).
#[cfg(windows)]
const WM_QUIT_QUICKFIND: u32 = 0x8000 + 4;

/// Set (or with None, remove) the global hotkey. Takes effect at once when the
/// tray window is running, else when it starts.
pub fn set_hotkey(spec: Option<(Hotkey, String)>) {
    if let Ok(mut d) = DESIRED.lock() {
        *d = spec;
    }
    #[cfg(windows)]
    {
        let h = HWND_SAVED.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(h as _, WM_REHOTKEY, 0, 0);
            }
        }
    }
}

/// The outcome of the latest hotkey registration with a counter that changes
/// each time: Ok(label) when it works, Err(text) when another app owns the keys.
pub fn hotkey_status() -> (u64, Option<Result<String, String>>) {
    let st = STATUS.lock().ok().and_then(|s| s.clone());
    (STATUS_SERIAL.load(Ordering::SeqCst), st)
}

#[cfg(windows)]
unsafe fn apply_hotkey(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
    UnregisterHotKey(hwnd, 1);
    let want = DESIRED.lock().ok().and_then(|d| d.clone());
    let result = match want {
        None => None,
        Some((hk, label)) => {
            if RegisterHotKey(hwnd, 1, hk.mods | MOD_NOREPEAT, hk.vk) != 0 {
                Some(Ok(label))
            } else {
                crate::applog::warn(format!("hotkey {label} could not be registered; another app owns it"));
                Some(Err(format!(
                    "{label} is already used by another app, so QuickFind can't use it. Pick another hotkey in Tools > Options."
                )))
            }
        }
    };
    if let Ok(mut s) = STATUS.lock() {
        *s = result;
    }
    STATUS_SERIAL.fetch_add(1, Ordering::SeqCst);
}

/// True when another copy of the program is already running (it is asked to show itself).
/// Tag on the WM_COPYDATA message that hands a folder to the running copy.
#[cfg(windows)]
const HANDOFF_TAG: usize = 0x5146_0001;
static HANDOFF: Mutex<Option<String>> = Mutex::new(None);

/// A folder another copy handed over (from "Search in QuickFind" in Explorer), taken once.
pub fn take_handoff() -> Option<String> {
    HANDOFF.lock().ok()?.take()
}

/// True when another copy is running; it is asked to show itself, searching in `location` if given.
pub fn already_running(location: Option<&str>) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
        use windows_sys::Win32::System::Threading::CreateMutexW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowExW, PostMessageW, SendMessageTimeoutW, HWND_MESSAGE, SMTO_ABORTIFHUNG, WM_COPYDATA,
        };
        let name: Vec<u16> = "QuickFind.SingleInstance".encode_utf16().chain([0]).collect();
        let _h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if GetLastError() != 183 {
            return false; // first copy: the mutex lives until the process ends
        }
        let class: Vec<u16> = "QuickFindTray".encode_utf16().chain([0]).collect();
        let w = FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
        if !w.is_null() {
            match location {
                Some(loc) => {
                    let text: Vec<u16> = loc.encode_utf16().collect();
                    let cds = COPYDATASTRUCT { dwData: HANDOFF_TAG, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut _ };
                    let mut result = 0;
                    SendMessageTimeoutW(w, WM_COPYDATA, 0, &cds as *const _ as isize, SMTO_ABORTIFHUNG, 3000, &mut result);
                }
                None => {
                    PostMessageW(w, 0x8000 + 2, 0, 0);
                }
            }
        }
        true
    }
    #[cfg(not(windows))]
    {
        let _ = location;
        false
    }
}

/// True once (after "Exit" was chosen in the tray menu).
pub fn take_exit() -> bool {
    EXIT.swap(false, Ordering::SeqCst)
}

#[cfg(windows)]
pub fn start(on_event: impl Fn(Event) + Send + Sync + 'static) {
    let _ = CALLBACK.set(Box::new(on_event));
    std::thread::spawn(|| unsafe { run() });
}

#[cfg(not(windows))]
pub fn start(_on_event: impl Fn(Event) + Send + Sync + 'static) {}

/// Take the icon out of the tray (call when the program exits).
pub fn remove() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
        let h = HWND_SAVED.load(Ordering::SeqCst);
        if h != 0 {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = h as _;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

#[cfg(windows)]
const WM_TRAY: u32 = 0x8000 + 1; // WM_APP + 1

#[cfg(windows)]
unsafe extern "system" fn wndproc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wp: windows_sys::Win32::Foundation::WPARAM,
    lp: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let fire = |e: Event| {
        if let Some(cb) = CALLBACK.get() {
            cb(e);
        }
    };
    match msg {
        WM_HOTKEY => fire(Event::Hotkey),
        WM_REHOTKEY => apply_hotkey(hwnd),
        m if m == 0x8000 + 2 => fire(Event::Show),
        WM_QUIT_QUICKFIND => {
            EXIT.store(true, Ordering::SeqCst);
            fire(Event::Exit);
        }
        WM_COPYDATA => {
            let cds = &*(lp as *const windows_sys::Win32::System::DataExchange::COPYDATASTRUCT);
            if cds.dwData != HANDOFF_TAG || cds.lpData.is_null() || cds.cbData > 64 * 1024 {
                return 0;
            }
            let units = std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2);
            if let Ok(mut h) = HANDOFF.lock() {
                *h = Some(String::from_utf16_lossy(units));
            }
            fire(Event::Show);
            return 1;
        }
        WM_TRAY => match (lp & 0xFFFF) as u32 {
            WM_LBUTTONUP => fire(Event::Show),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                let show: Vec<u16> = "Show QuickFind".encode_utf16().chain([0]).collect();
                let exit: Vec<u16> = "Exit".encode_utf16().chain([0]).collect();
                AppendMenuW(menu, MF_STRING, 1, show.as_ptr());
                AppendMenuW(menu, MF_STRING, 2, exit.as_ptr());
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
                DestroyMenu(menu);
                match cmd {
                    1 => fire(Event::Show),
                    2 => {
                        EXIT.store(true, Ordering::SeqCst);
                        fire(Event::Exit);
                    }
                    _ => {}
                }
            }
            _ => {}
        },
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(windows)]
unsafe fn run() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    let hinst = GetModuleHandleW(std::ptr::null());
    let class: Vec<u16> = "QuickFindTray".encode_utf16().chain([0]).collect();
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let hwnd =
        CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), hinst, std::ptr::null());
    if hwnd.is_null() {
        return;
    }
    HWND_SAVED.store(hwnd as isize, Ordering::SeqCst);
    apply_hotkey(hwnd);

    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    // Prefer the embedded exe icon (resource id 1); fall back to the generic app icon.
    nid.hIcon = LoadIconW(hinst, 1 as _);
    if nid.hIcon.is_null() {
        nid.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
    }
    let tip = match DESIRED.lock().ok().and_then(|d| d.clone()) {
        Some((_, label)) => format!("QuickFind  ({label})"),
        None => "QuickFind".to_string(),
    };
    for (i, c) in tip.encode_utf16().enumerate().take(127) {
        nid.szTip[i] = c;
    }
    Shell_NotifyIconW(NIM_ADD, &nid);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
