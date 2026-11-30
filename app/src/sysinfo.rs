//! System helpers: drive labels, start with Windows, run as administrator.

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// "Windows (C:)" style label for a drive root such as "C:".
pub fn volume_label(root: &str) -> String {
    let letter = root.trim_end_matches(['\\', ':']).to_string();
    #[allow(unused_mut)]
    let mut name = String::new();
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
        let path = wide(&format!("{letter}:\\"));
        let mut buf = [0u16; 262];
        let ok = GetVolumeInformationW(
            path.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        );
        if ok != 0 {
            let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
            name = String::from_utf16_lossy(&buf[..n]);
        }
    }
    if name.is_empty() {
        name = "Local Disk".into();
    }
    format!("{name} ({}:)", letter.to_uppercase())
}

// The Run key is written with the registry API directly. Launching a hidden `reg.exe`
// to add a Run entry is a classic malware persistence pattern, and antivirus
// heuristics flag programs that do it.
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_VALUE: &str = "QuickFind";

/// Is the program set to start with Windows?
pub fn startup_enabled() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        let (key, name) = (wide(RUN_KEY), wide(RUN_VALUE));
        let mut size = 0u32;
        let r = RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size);
        return r == ERROR_SUCCESS;
    }
    #[cfg(not(windows))]
    false
}

pub fn set_startup(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
        let (key, name) = (wide(RUN_KEY), wide(RUN_VALUE));
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let value = wide(&format!("\"{}\"", exe.display()));
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                );
            }
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
    #[cfg(not(windows))]
    let _ = on;
}

/// Start a second copy with administrator rights (the caller then exits). False if cancelled.
pub fn run_as_admin() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let Ok(exe) = std::env::current_exe() else { return false };
        let (verb, file) = (wide("runas"), wide(&exe.to_string_lossy()));
        let r = ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
        return r as usize > 32;
    }
    #[cfg(not(windows))]
    false
}
