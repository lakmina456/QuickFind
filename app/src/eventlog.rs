//! Errors and warnings also go to the Windows Application event log (source
//! "QuickFind"), where IT tools already collect them. The MSI registers the
//! source; without it Event Viewer still shows the text, with a note that the
//! description is missing.

#[cfg(windows)]
pub fn report(level: &str, msg: &str) {
    use windows_sys::Win32::System::EventLog::{
        DeregisterEventSource, RegisterEventSourceW, ReportEventW, EVENTLOG_ERROR_TYPE, EVENTLOG_WARNING_TYPE,
    };
    let kind = match level {
        "ERROR" => EVENTLOG_ERROR_TYPE,
        "WARN" => EVENTLOG_WARNING_TYPE,
        _ => return,
    };
    if !enabled() {
        return;
    }
    let source: Vec<u16> = "QuickFind".encode_utf16().chain([0]).collect();
    let text: Vec<u16> = msg.encode_utf16().chain([0]).collect();
    unsafe {
        let h = RegisterEventSourceW(std::ptr::null(), source.as_ptr());
        if h.is_null() {
            return;
        }
        let strings = [text.as_ptr()];
        ReportEventW(h, kind, 0, 1000, std::ptr::null_mut(), 1, 0, strings.as_ptr(), std::ptr::null());
        DeregisterEventSource(h);
    }
}

#[cfg(not(windows))]
pub fn report(_level: &str, _msg: &str) {}

/// Policy or settings can turn event-log entries off.
#[cfg(windows)]
fn enabled() -> bool {
    !crate::policy::get_bool("DisableEventLog").unwrap_or(false)
}
