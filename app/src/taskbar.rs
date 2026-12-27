//! Windows taskbar button: a progress bar and tooltip while QuickFind is scanning drives
//! or still working through a slow search. Other systems have nothing to update.

/// What the taskbar should show this frame.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Nothing running; the button is a plain icon again.
    Idle,
    /// Drive scan. `done` is 0..=1000, matching the status-bar fraction.
    Scan { done: u64, found: u64 },
    /// A search or content pass that has taken long enough to notice.
    Busy { kind: Busy },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Busy {
    Search,
    Content,
    CatchUp,
}

/// Push `mode` to the taskbar for this window. Safe to call every frame; unchanged state is skipped.
pub fn show(frame: &eframe::Frame, mode: Mode) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(RawWindowHandle::Win32(w)) = frame.window_handle().map(|h| h.as_raw()) else { return };
        windows::show(w.hwnd.get(), mode);
    }
    #[cfg(not(windows))]
    {
        let _ = (frame, mode);
    }
}

/// Map the status-bar scan fraction (0..1) onto the taskbar's 0..=1000 scale.
pub fn scan_done(fraction: f32) -> u64 {
    (fraction.clamp(0.0, 1.0) * 1000.0).round() as u64
}

#[cfg(windows)]
mod windows {
    use super::{Busy, Mode};
    use crate::platform::thousands;
    use std::cell::RefCell;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL};

    thread_local! {
        static LIST: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
        static LAST: RefCell<Mode> = const { RefCell::new(Mode::Idle) };
        static LAST_TIP: RefCell<String> = const { RefCell::new(String::new()) };
    }

    pub fn show(hwnd: isize, mode: Mode) {
        if hwnd == 0 {
            return;
        }
        let Some(list) = taskbar() else { return };
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        let tip = tooltip(mode);
        LAST.with(|last| {
            let mut last = last.borrow_mut();
            let kind_changed = kind(*last) != kind(mode);
            if kind_changed {
                crate::applog::info(format!("taskbar {}", tip_or_idle(mode)));
            }
            let scan_moved = matches!(( *last, mode ), (Mode::Scan { done: a, .. }, Mode::Scan { done: b, .. }) if a != b);
            if kind_changed || scan_moved {
                unsafe {
                    match mode {
                        Mode::Idle => {
                            let _ = list.SetProgressState(hwnd, TBPF_NOPROGRESS);
                        }
                        Mode::Scan { done, .. } => {
                            if kind_changed {
                                let _ = list.SetProgressState(hwnd, TBPF_NORMAL);
                            }
                            let _ = list.SetProgressValue(hwnd, done.min(1000), 1000);
                        }
                        Mode::Busy { .. } => {
                            let _ = list.SetProgressState(hwnd, TBPF_INDETERMINATE);
                        }
                    }
                }
                *last = mode;
            }
        });
        LAST_TIP.with(|last| {
            let mut last = last.borrow_mut();
            if *last != tip {
                unsafe {
                    let _ = list.SetThumbnailTooltip(hwnd, &HSTRING::from(tip.as_str()));
                }
                *last = tip;
            }
        });
    }

    fn kind(mode: Mode) -> u8 {
        match mode {
            Mode::Idle => 0,
            Mode::Scan { .. } => 1,
            Mode::Busy { kind: Busy::Search } => 2,
            Mode::Busy { kind: Busy::Content } => 3,
            Mode::Busy { kind: Busy::CatchUp } => 4,
        }
    }

    fn tip_or_idle(mode: Mode) -> String {
        let tip = tooltip(mode);
        if tip.is_empty() {
            "idle".into()
        } else {
            tip
        }
    }

    fn tooltip(mode: Mode) -> String {
        match mode {
            Mode::Idle => String::new(),
            Mode::Scan { found, .. } => format!("Scanning {} files and folders", thousands(found)),
            Mode::Busy { kind: Busy::Search } => "Searching\u{2026}".into(),
            Mode::Busy { kind: Busy::Content } => "Reading file contents\u{2026}".into(),
            Mode::Busy { kind: Busy::CatchUp } => "Index catching up\u{2026}".into(),
        }
    }

    fn taskbar() -> Option<ITaskbarList3> {
        LIST.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                unsafe {
                    let list: ITaskbarList3 = match CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                        Ok(list) => list,
                        Err(e) => {
                            crate::applog::warn(format!("taskbar list: {e}"));
                            return None;
                        }
                    };
                    if let Err(e) = list.HrInit() {
                        crate::applog::warn(format!("taskbar init: {e}"));
                        return None;
                    }
                    *slot = Some(list);
                }
            }
            slot.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::scan_done;

    #[test]
    fn scan_done_stays_on_the_taskbar_scale() {
        assert_eq!(scan_done(-1.0), 0);
        assert_eq!(scan_done(0.0), 0);
        assert_eq!(scan_done(0.5), 500);
        assert_eq!(scan_done(1.0), 1000);
        assert_eq!(scan_done(1.4), 1000);
    }
}
