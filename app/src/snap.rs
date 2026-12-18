//! Windows 11 window behaviour for the custom title bar: the snap layouts flyout when the mouse
//! rests on the maximize button, and rounded corners. The title bar is drawn by the app, so
//! Windows is told where the maximize button is by answering WM_NCHITTEST with HTMAXBUTTON.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// The maximize button in physical pixels of the window: left, top, right, bottom (0s: none).
static MAX_BUTTON: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
static HOVER: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
static PRESSED: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
static CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

/// Where the maximize button was drawn this frame, in points, and the scale to pixels.
pub fn set_max_button(rect: eframe::egui::Rect, ppp: f32) {
    let v = [rect.left() * ppp, rect.top() * ppp, rect.right() * ppp, rect.bottom() * ppp];
    for (slot, x) in MAX_BUTTON.iter().zip(v) {
        slot.store(x.round() as i32, Ordering::Relaxed);
    }
}

/// The mouse is over the maximize button (Windows reports it there, not to the app).
pub fn max_hovered() -> bool {
    HOVER.load(Ordering::Relaxed)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn inside(x: i32, y: i32) -> bool {
    let [l, t, r, b] = [0, 1, 2, 3].map(|i| MAX_BUTTON[i].load(Ordering::Relaxed));
    r > l && x >= l && x < r && y >= t && y < b
}

#[cfg_attr(not(windows), allow(dead_code))]
fn set_hover(on: bool) {
    if HOVER.swap(on, Ordering::Relaxed) != on {
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }
}

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Hook the main window, once, the first frame its handle is available.
pub fn hook(ctx: &eframe::egui::Context, frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if INSTALLED.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(RawWindowHandle::Win32(w)) = frame.window_handle().map(|h| h.as_raw()) {
        INSTALLED.store(true, Ordering::Relaxed);
        install(w.hwnd.get(), ctx);
    }
}

#[cfg(windows)]
fn install(hwnd: isize, ctx: &eframe::egui::Context) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    let _ = CTX.set(ctx.clone());
    let hwnd = hwnd as windows_sys::Win32::Foundation::HWND;
    unsafe {
        SetWindowSubclass(hwnd, Some(subclass), 0x5146, 0);
        // A window without the system frame loses Windows 11's rounded corners unless asked.
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &corner as *const _ as _, std::mem::size_of_val(&corner) as u32);
    }
}

#[cfg(not(windows))]
fn install(_hwnd: isize, _ctx: &eframe::egui::Context) {}

#[cfg(windows)]
unsafe extern "system" fn subclass(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wp: windows_sys::Win32::Foundation::WPARAM,
    lp: windows_sys::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, ShowWindow, HTMAXBUTTON, SW_MAXIMIZE, SW_RESTORE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
        WM_NCMOUSEMOVE,
    };
    match msg {
        WM_NCHITTEST => {
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(hwnd, &mut pt);
            if inside(pt.x, pt.y) {
                set_hover(true);
                return HTMAXBUTTON as isize;
            }
            set_hover(false);
        }
        WM_NCMOUSEMOVE if wp == HTMAXBUTTON as usize => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
        }
        WM_NCMOUSELEAVE => set_hover(false),
        WM_NCLBUTTONDOWN if wp == HTMAXBUTTON as usize => {
            PRESSED.store(true, Ordering::Relaxed);
            return 0;
        }
        WM_NCLBUTTONUP if wp == HTMAXBUTTON as usize => {
            if PRESSED.swap(false, Ordering::Relaxed) {
                ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
            }
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_area() {
        set_max_button(eframe::egui::Rect::from_min_max(eframe::egui::pos2(100.0, 0.0), eframe::egui::pos2(146.0, 44.0)), 1.5);
        assert!(inside(150, 10));
        assert!(!inside(149, 70));
        assert!(!inside(220, 10));
    }
}
