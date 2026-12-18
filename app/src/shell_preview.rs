//! Word, Excel, PowerPoint, Outlook and other previews through the Windows preview handlers
//! (IPreviewHandler), the same ones Explorer's preview pane uses. The handler draws into a child
//! window placed over the inspector's preview area. Pictures and PDFs keep their own faster path.

/// Extensions tried with a preview handler, when one is registered for them.
#[cfg_attr(not(windows), allow(dead_code))]
pub const EXTS: [&str; 16] =
    ["doc", "docx", "docm", "rtf", "odt", "xls", "xlsx", "xlsm", "ods", "ppt", "pptx", "pptm", "odp", "msg", "vsdx", "one"];

/// A preview handler showing one file.
#[cfg(windows)]
pub struct Host {
    pub path: String,
    handler: windows::Win32::UI::Shell::IPreviewHandler,
    child: windows_sys::Win32::Foundation::HWND,
    shown: Option<[i32; 4]>,
}

#[cfg(windows)]
const PREVIEW_HANDLER: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";

/// True when a preview handler is registered for this extension.
#[cfg(windows)]
pub fn supported(ext: &str) -> bool {
    EXTS.contains(&ext) && handler_clsid(ext).is_some()
}

#[cfg(not(windows))]
pub fn supported(_ext: &str) -> bool {
    false
}

#[cfg(windows)]
fn handler_clsid(ext: &str) -> Option<windows::core::GUID> {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION};
    let mut buf = [0u16; 64];
    let mut len = buf.len() as u32;
    unsafe {
        let hr = AssocQueryStringW(
            ASSOCF_INIT_DEFAULTTOSTAR,
            ASSOCSTR_SHELLEXTENSION,
            &HSTRING::from(format!(".{ext}")),
            &HSTRING::from(PREVIEW_HANDLER),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        if hr.is_err() {
            return None;
        }
        windows::Win32::System::Com::CLSIDFromString(windows::core::PCWSTR(buf.as_ptr())).ok()
    }
}

#[cfg(windows)]
impl Host {
    /// Load the handler for `path` into a hidden child window of `parent`.
    pub fn open(parent: isize, path: &str, ext: &str) -> Option<Host> {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, STGM_READ, STGM_SHARE_DENY_NONE};
        use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
        use windows::Win32::UI::Shell::{
            IInitializeWithItem, IPreviewHandler, IShellItem, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_CHILD, WS_CLIPCHILDREN,
        };
        let clsid = handler_clsid(ext)?;
        unsafe {
            let handler: IPreviewHandler = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER).ok()?;
            let mode = (STGM_READ | STGM_SHARE_DENY_NONE).0;
            let wide = HSTRING::from(path);
            let ready = if let Ok(init) = handler.cast::<IInitializeWithFile>() {
                init.Initialize(&wide, mode).is_ok()
            } else if let Ok(init) = handler.cast::<IInitializeWithStream>() {
                match SHCreateStreamOnFileEx(&wide, mode, 0, false, None) {
                    Ok(stream) => init.Initialize(&stream, mode).is_ok(),
                    Err(_) => false,
                }
            } else if let Ok(init) = handler.cast::<IInitializeWithItem>() {
                match SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
                    Ok(item) => init.Initialize(&item, mode).is_ok(),
                    Err(_) => false,
                }
            } else {
                false
            };
            if !ready {
                return None;
            }
            let parent = parent as windows_sys::Win32::Foundation::HWND;
            // The handler's window must not be painted over by the app's own drawing.
            let style = GetWindowLongPtrW(parent, GWL_STYLE);
            SetWindowLongPtrW(parent, GWL_STYLE, style | WS_CLIPCHILDREN as isize);
            let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
            let child = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                parent,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if child.is_null() {
                let _ = handler.Unload();
                return None;
            }
            let rect = windows::Win32::Foundation::RECT { left: 0, top: 0, right: 1, bottom: 1 };
            let hwnd = windows::Win32::Foundation::HWND(child as _);
            if handler.SetWindow(hwnd, &rect).is_err() || handler.DoPreview().is_err() {
                let _ = handler.Unload();
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(child);
                return None;
            }
            Some(Host { path: path.to_string(), handler, child, shown: None })
        }
    }

    /// Show the preview at `rect` (physical pixels in the window: left, top, right, bottom), or hide it.
    pub fn place(&mut self, rect: Option<[i32; 4]>) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA};
        if rect == self.shown {
            return;
        }
        unsafe {
            match rect {
                Some([l, t, r, b]) => {
                    SetWindowPos(self.child, std::ptr::null_mut(), l, t, r - l, b - t, SWP_NOZORDER | SWP_NOACTIVATE);
                    let inner = windows::Win32::Foundation::RECT { left: 0, top: 0, right: r - l, bottom: b - t };
                    let _ = self.handler.SetRect(&inner);
                    ShowWindow(self.child, SW_SHOWNA);
                }
                None => {
                    ShowWindow(self.child, SW_HIDE);
                }
            }
        }
        self.shown = rect;
    }
}

#[cfg(windows)]
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            let _ = self.handler.Unload();
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(self.child);
        }
    }
}

/// Other systems have no preview handlers; the type exists so the window code stays the same.
#[cfg(not(windows))]
pub struct Host {
    pub path: String,
}

#[cfg(not(windows))]
impl Host {
    pub fn open(_parent: isize, _path: &str, _ext: &str) -> Option<Host> {
        None
    }
    pub fn place(&mut self, _rect: Option<[i32; 4]>) {}
}
