//! Minimal HTTPS requests over WinHTTP (system proxy, system certificates, redirects followed),
//! for update checks and opt-in telemetry.

pub fn get_bytes(url: &str, accept: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    get(url, accept, |chunk| {
        if out.len() + chunk.len() > max {
            return Err("The answer was unexpectedly large".into());
        }
        out.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(out)
}

/// GET `url`, handing the body to `sink` piece by piece. Anything but HTTP 200 is an error.
pub fn get(url: &str, accept: &str, sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let headers = format!("Accept: {accept}\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
    send("GET", url, &headers, &[], sink)
}

/// POST `body` to `url`. Anything but a 2xx answer is an error; the answer's body is ignored.
pub fn post(url: &str, content_type: &str, body: &[u8]) -> Result<(), String> {
    send("POST", url, &format!("Content-Type: {content_type}\r\n"), body, |_| Ok(()))
}

#[cfg(not(windows))]
fn send(_verb: &str, _url: &str, _headers: &str, _body: &[u8], _sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    Err("Network requests are available on Windows only".into())
}

#[cfg(windows)]
fn send(verb: &str, url: &str, headers: &str, body: &[u8], mut sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn last_error() -> String {
        match unsafe { GetLastError() } {
            12002 => "The connection timed out".into(),
            12007 | 12029 => "No internet connection (the server could not be reached)".into(),
            12175 | 12045 | 12169 => "The secure connection to the server failed".into(),
            c => format!("Network error {c}"),
        }
    }

    unsafe {
        let url_w = wide(url);
        let mut uc: URL_COMPONENTS = std::mem::zeroed();
        uc.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
        // Non-zero lengths with null pointers: WinHTTP points into `url_w`.
        uc.dwSchemeLength = u32::MAX;
        uc.dwHostNameLength = u32::MAX;
        uc.dwUrlPathLength = u32::MAX;
        uc.dwExtraInfoLength = u32::MAX;
        if WinHttpCrackUrl(url_w.as_ptr(), 0, 0, &mut uc) == 0 {
            return Err("Bad address".into());
        }
        if uc.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err("Only HTTPS addresses are used".into());
        }
        let host: Vec<u16> = std::slice::from_raw_parts(uc.lpszHostName, uc.dwHostNameLength as usize).iter().copied().chain([0]).collect();
        let path_len = (uc.dwUrlPathLength + uc.dwExtraInfoLength) as usize;
        let path: Vec<u16> = if path_len == 0 {
            wide("/")
        } else {
            std::slice::from_raw_parts(uc.lpszUrlPath, path_len).iter().copied().chain([0]).collect()
        };

        let agent = wide(&format!("QuickFind/{}", crate::update::CURRENT));
        let mut session = Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            session = Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, std::ptr::null(), std::ptr::null(), 0));
        }
        if session.0.is_null() {
            return Err(last_error());
        }
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 20_000, 30_000);
        let tls: u32 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, &tls as *const u32 as *const c_void, 4) == 0 {
            let tls12: u32 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2; // TLS 1.3 unknown to older Windows 10
            WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, &tls12 as *const u32 as *const c_void, 4);
        }
        let connect = Handle(WinHttpConnect(session.0, host.as_ptr(), uc.nPort, 0));
        if connect.0.is_null() {
            return Err(last_error());
        }
        let verb_w = wide(verb);
        let req = Handle(WinHttpOpenRequest(
            connect.0,
            verb_w.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(last_error());
        }
        let headers = wide(headers);
        let len = body.len() as u32;
        let data = if body.is_empty() { std::ptr::null() } else { body.as_ptr() as *const c_void };
        if WinHttpSendRequest(req.0, headers.as_ptr(), u32::MAX, data, len, len, 0) == 0
            || WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0
        {
            return Err(last_error());
        }
        let mut code: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut code as *mut u32 as *mut c_void,
            &mut len,
            std::ptr::null_mut(),
        );
        match code {
            200 => {}
            201..=299 if verb == "POST" => return Ok(()),
            403 | 429 => return Err("The server is limiting requests right now; try again later".into()),
            c => return Err(format!("The server answered HTTP {c}")),
        }
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(last_error());
            }
            if read == 0 {
                return Ok(());
            }
            sink(&buf[..read as usize])?;
        }
    }
}
