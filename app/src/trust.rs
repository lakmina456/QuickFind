//! Who signed a file: Authenticode checks before an update is run.
//!
//! The SHA-256 published with a release proves the file arrived intact, but it comes from
//! the same place as the file. The signature proves who built it. Before running an update,
//! QuickFind asks Windows (WinVerifyTrust) whether the file's signature is valid, reads the
//! publisher's name, and compares it with the publisher of the running copy (or with the
//! name built in through the QUICKFIND_PUBLISHER variable at build time).

use std::path::Path;

/// Publisher name built into release builds (empty or missing in local builds).
pub const EXPECTED_PUBLISHER: Option<&str> = option_env!("QUICKFIND_PUBLISHER");

/// What the signature check found.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))] // only Windows reads signatures
pub enum Signature {
    /// Valid signature from this publisher.
    Signed(String),
    Unsigned,
}

/// Decide whether a downloaded update may run.
///
/// * With a built-in publisher name, the download must be signed by exactly that publisher.
/// * Otherwise, if the running copy is signed, the download must carry the same publisher.
/// * An unsigned running copy (a local or test build) accepts an update on its checksum alone.
pub fn decide(running: &Signature, download: &Signature, expected: Option<&str>) -> Result<(), String> {
    let want = match expected.map(str::trim).filter(|s| !s.is_empty()) {
        Some(e) => Some(e.to_string()),
        None => match running {
            Signature::Signed(p) => Some(p.clone()),
            Signature::Unsigned => None,
        },
    };
    match (want, download) {
        (None, _) => Ok(()),
        (Some(w), Signature::Signed(p)) if p.eq_ignore_ascii_case(&w) => Ok(()),
        (Some(w), Signature::Signed(p)) => Err(format!("The update is signed by \"{p}\", not by \"{w}\", so it was not run")),
        (Some(_), Signature::Unsigned) => Err("The update is not signed, so it was not run".into()),
    }
}

/// Check an update file against the running copy. Ok means it may run.
pub fn check_update(file: &Path) -> Result<(), String> {
    let download = verify(file)?;
    let running = std::env::current_exe().ok().map(|p| verify(&p)).transpose()?.unwrap_or(Signature::Unsigned);
    decide(&running, &download, EXPECTED_PUBLISHER)
}

#[cfg(not(windows))]
pub fn verify(_file: &Path) -> Result<Signature, String> {
    Ok(Signature::Unsigned)
}

/// Ask Windows whether the file's Authenticode signature is valid, and read its publisher.
#[cfg(windows)]
pub fn verify(file: &Path) -> Result<Signature, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Security::WinTrust::*;
    const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;
    const TRUST_E_SUBJECT_FORM_UNKNOWN: i32 = 0x800B_0003_u32 as i32;
    const TRUST_E_PROVIDER_UNKNOWN: i32 = 0x800B_0001_u32 as i32;
    let path: Vec<u16> = file.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    let status = unsafe {
        let mut info: WINTRUST_FILE_INFO = std::mem::zeroed();
        info.cbStruct = std::mem::size_of::<WINTRUST_FILE_INFO>() as u32;
        info.pcwszFilePath = path.as_ptr();
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut info;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let r = WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data as *mut WINTRUST_DATA as *mut c_void);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data as *mut WINTRUST_DATA as *mut c_void);
        r
    };
    match status {
        0 => Ok(Signature::Signed(publisher(&path).unwrap_or_default())),
        TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => Ok(Signature::Unsigned),
        other => Err(format!("The file's signature is not valid (0x{:08X})", other as u32)),
    }
}

/// The signer's display name from the file's embedded signature.
#[cfg(windows)]
fn publisher(path: &[u16]) -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Security::Cryptography::*;
    unsafe {
        let (mut enc, mut ctype, mut fmt) = (0u32, 0u32, 0u32);
        let mut store: HCERTSTORE = std::ptr::null_mut();
        let mut msg: *mut c_void = std::ptr::null_mut();
        if CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            path.as_ptr() as *const c_void,
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            &mut enc,
            &mut ctype,
            &mut fmt,
            &mut store,
            &mut msg,
            std::ptr::null_mut(),
        ) == 0
        {
            return None;
        }
        let mut name = None;
        let mut size = 0u32;
        if CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, std::ptr::null_mut(), &mut size) != 0 && size > 0 {
            let mut buf = vec![0u8; size as usize];
            if CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, buf.as_mut_ptr() as *mut c_void, &mut size) != 0 {
                let signer = &*(buf.as_ptr() as *const CMSG_SIGNER_INFO);
                let mut ci: CERT_INFO = std::mem::zeroed();
                ci.Issuer = signer.Issuer;
                ci.SerialNumber = signer.SerialNumber;
                let cert = CertFindCertificateInStore(
                    store,
                    X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                    0,
                    CERT_FIND_SUBJECT_CERT,
                    &ci as *const CERT_INFO as *const c_void,
                    std::ptr::null(),
                );
                if !cert.is_null() {
                    let mut out = vec![0u16; 512];
                    let n =
                        CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), out.as_mut_ptr(), out.len() as u32);
                    if n > 1 {
                        name = Some(String::from_utf16_lossy(&out[..n as usize - 1]));
                    }
                    CertFreeCertificateContext(cert);
                }
            }
        }
        CertCloseStore(store, 0);
        CryptMsgClose(msg);
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions() {
        let acme = Signature::Signed("Acme Ltd".into());
        let other = Signature::Signed("Someone Else".into());
        let none = Signature::Unsigned;
        assert!(decide(&acme, &acme, None).is_ok());
        assert!(decide(&acme, &other, None).is_err());
        assert!(decide(&acme, &none, None).is_err());
        assert!(decide(&none, &none, None).is_ok());
        assert!(decide(&none, &other, Some("Acme Ltd")).is_err());
        assert!(decide(&none, &Signature::Signed("ACME LTD".into()), Some("Acme Ltd")).is_ok());
        assert!(decide(&none, &none, Some("")).is_ok());
    }
}
