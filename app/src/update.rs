//! Updates from GitHub Releases.
//!
//! * A quiet check runs shortly after start (and once a day while the app keeps running).
//!   Nothing is shown unless a newer release exists; failures stay silent.
//! * The user decides when to download. The file is checked against the SHA-256 digest
//!   GitHub publishes for every release asset (or a `SHA256SUMS.txt` asset) before use.
//! * An installed copy (Inno Setup, `unins000.exe` next to the program) runs the new
//!   setup silently; a portable copy swaps its own `.exe` and starts the new one.
//!
//! * Before anything runs, its Authenticode signature is checked (see trust.rs): it must
//!   be valid and come from the same publisher as the running copy.
//! * IT can turn updates off, pin a version or point to an internal feed by policy
//!   (DisableUpdates, PinVersion, UpdateFeedUrl). A copy in Program Files that was not
//!   installed by our setup (for example an MSI) never replaces itself.
//!
//! Network access uses WinHTTP, so the system proxy and certificate store apply and
//! no TLS library is bundled.

use eframe::egui;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// GitHub `owner/name` the releases come from.
pub const REPO: &str = "lakmina456/QuickFind";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// First automatic check: late enough not to compete with loading the index.
const FIRST_CHECK: Duration = Duration::from_secs(8);
/// Re-check interval for a copy that keeps running (tray / close-to-tray).
const RECHECK: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_JSON: usize = 4 << 20;

static AUTO: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub date: String,
    /// The file this copy can update itself from (None: only the release page).
    pub asset: Option<Asset>,
}

#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        got: u64,
        total: u64,
    },
    Ready {
        release: Release,
        file: PathBuf,
    },
    Failed {
        error: String,
        release: Option<Release>,
    },
}

impl Status {
    pub fn release(&self) -> Option<&Release> {
        match self {
            Status::Available(r) | Status::Downloading { release: r, .. } | Status::Ready { release: r, .. } => Some(r),
            Status::Failed { release, .. } => release.as_ref(),
            _ => None,
        }
    }

    fn busy(&self) -> bool {
        matches!(self, Status::Checking | Status::Downloading { .. })
    }
}

/// Owned by the window; cheap to clone into worker threads.
#[derive(Clone)]
pub struct Updater {
    status: Arc<Mutex<Status>>,
    ctx: egui::Context,
}

impl Updater {
    /// Start the background checker (it waits `FIRST_CHECK` first, and only checks while enabled).
    pub fn start(ctx: egui::Context, auto: bool) -> Updater {
        AUTO.store(auto, Ordering::Relaxed);
        let u = Updater { status: Arc::default(), ctx };
        let bg = u.clone();
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                std::thread::sleep(FIRST_CHECK);
                cleanup();
                loop {
                    if AUTO.load(Ordering::Relaxed) {
                        bg.check_now();
                    }
                    std::thread::sleep(RECHECK);
                }
            })
            .ok();
        u
    }

    pub fn set_auto(on: bool) {
        AUTO.store(on, Ordering::Relaxed);
    }

    pub fn status(&self) -> Status {
        self.status.lock().clone()
    }

    fn set(&self, s: Status) {
        {
            let mut g = self.status.lock();
            *g = s;
        }
        self.ctx.request_repaint();
    }

    /// Check on a worker thread (for "Check for updates" in the menus).
    pub fn check(&self) {
        let u = self.clone();
        std::thread::spawn(move || u.check_now());
    }

    fn check_now(&self) {
        {
            let mut g = self.status.lock();
            // Never disturb a download in progress or one waiting to be installed.
            if g.busy() || matches!(*g, Status::Ready { .. }) {
                return;
            }
            *g = Status::Checking;
        }
        self.ctx.request_repaint();
        if updates_off() {
            self.set(Status::Failed { error: OFF_BY_POLICY.into(), release: None });
            return;
        }
        let s = match latest() {
            Ok(Some(r)) => Status::Available(r),
            Ok(None) => Status::UpToDate,
            Err(error) => Status::Failed { error, release: None },
        };
        self.set(s);
    }

    /// Download and verify the update on a worker thread.
    pub fn download(&self) {
        if updates_off() {
            return;
        }
        let Some(release) = self.status().release().cloned() else { return };
        let Some(asset) = release.asset.clone() else { return };
        if self.status().busy() {
            return;
        }
        self.set(Status::Downloading { release: release.clone(), got: 0, total: asset.size });
        let u = self.clone();
        std::thread::spawn(move || {
            let s = match fetch_asset(&asset, |got| {
                {
                    let mut g = u.status.lock();
                    if let Status::Downloading { got: n, .. } = &mut *g {
                        *n = got;
                    }
                }
                u.ctx.request_repaint_after(Duration::from_millis(100));
            }) {
                Ok(file) => Status::Ready { release, file },
                Err(error) => Status::Failed { error, release: Some(release) },
            };
            u.set(s);
        });
    }

    /// Hand over to the new version. On Ok the caller must exit the app right away.
    pub fn install(&self) -> Result<(), String> {
        let Status::Ready { file, release } = self.status() else { return Err("Nothing to install yet".into()) };
        let r = if updates_off() { Err(OFF_BY_POLICY.to_string()) } else { crate::trust::check_update(&file).and_then(|_| apply(&file)) };
        if let Err(e) = &r {
            self.set(Status::Failed { error: e.clone(), release: Some(release) });
        }
        r
    }
}

/// `CARGO_PKG_VERSION`-style comparison: is `latest` newer than `current`?
/// Accepts a leading `v`; a pre-release (`1.2.0-beta`) is older than its release.
pub fn is_newer(latest: &str, current: &str) -> bool {
    fn parse(v: &str) -> Option<([u64; 3], Option<String>)> {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let v = v.split('+').next()?;
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (v, None),
        };
        let mut n = [0u64; 3];
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        for (i, p) in parts.iter().enumerate() {
            n[i] = p.parse().ok()?;
        }
        Some((n, pre))
    }
    let (Some((a, ap)), Some((b, bp))) = (parse(latest), parse(current)) else { return false };
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (ap, bp) {
            (None, Some(_)) => true,
            (Some(x), Some(y)) => x > y,
            _ => false,
        },
    }
}

const OFF_BY_POLICY: &str = "Updates are turned off by your organization.";

fn updates_off() -> bool {
    crate::policy::get_bool("DisableUpdates") == Some(true)
}

/// Where to ask for the latest release: GitHub, or an internal feed set by policy (https only).
pub fn feed_url() -> String {
    match crate::policy::get_string("UpdateFeedUrl").map(|u| u.trim().to_string()) {
        Some(u) if u.to_ascii_lowercase().starts_with("https://") => u,
        Some(u) if !u.is_empty() => {
            crate::applog::warn(format!("UpdateFeedUrl policy ignored: not an https address ({u})"));
            default_feed()
        }
        _ => default_feed(),
    }
}

fn default_feed() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// The host part of an https address ("https://h/x" -> "h").
fn host(url: &str) -> &str {
    url.strip_prefix("https://").unwrap_or("").split(['/', '?', '#']).next().unwrap_or("")
}

/// May a download come from this address? GitHub's, or the internal feed's own host.
fn allowed_download(url: &str, feed: &str) -> bool {
    url.starts_with("https://github.com/")
        || (feed != default_feed() && !host(feed).is_empty() && url.starts_with("https://") && host(url).eq_ignore_ascii_case(host(feed)))
}

/// Should this release be offered? Newer than the running copy, or exactly the pinned version.
pub fn wanted(tag: &str, current: &str, pin: Option<&str>) -> bool {
    match pin.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            let norm = |v: &str| v.trim().trim_start_matches(['v', 'V']).to_string();
            norm(tag) == norm(p) && norm(tag) != norm(current)
        }
        None => is_newer(tag, current),
    }
}

/// Ask GitHub (or the internal feed) for the latest published release. Ok(None): this copy is current.
fn latest() -> Result<Option<Release>, String> {
    let url = feed_url();
    let body = match http::get_bytes(&url, "application/vnd.github+json", MAX_JSON) {
        Err(e) if e.contains("HTTP 404") => return Ok(None), // nothing published yet
        r => r?,
    };
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "The update server sent an unexpected answer".to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or_default();
    if tag.is_empty() || v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return Ok(None);
    }
    if !wanted(tag, CURRENT, crate::policy::get_string("PinVersion").as_deref()) {
        return Ok(None);
    }
    let self_update = is_installed() || !managed_location();
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let pick =
        |want: &dyn Fn(&str) -> bool| assets.iter().find(|a| a["name"].as_str().is_some_and(|n| want(&n.to_ascii_lowercase()))).cloned();
    let chosen = if !self_update {
        None
    } else if is_installed() {
        pick(&|n| n.starts_with("quickfind-setup") && n.ends_with(".exe"))
    } else {
        pick(&|n| n == "quickfind.exe")
    };
    let mut sums: Option<String> = None;
    let asset = chosen.and_then(|a| {
        let name = a["name"].as_str()?.to_string();
        let url = a["browser_download_url"].as_str()?.to_string();
        if !allowed_download(&url, &feed_url()) {
            return None;
        }
        let sha256 = match a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")) {
            Some(h) => h.to_ascii_lowercase(),
            None => {
                // Older releases: look the file up in a SHA256SUMS.txt asset.
                let sums_url = pick(&|n| n == "sha256sums.txt")?["browser_download_url"].as_str()?.to_string();
                let text = sums.get_or_insert_with(|| {
                    http::get_bytes(&sums_url, "application/octet-stream", 1 << 20)
                        .map(|b| String::from_utf8_lossy(&b).into_owned())
                        .unwrap_or_default()
                });
                text.lines().find_map(|l| {
                    let (h, f) = l.split_once(char::is_whitespace)?;
                    (f.trim().trim_start_matches('*') == name).then(|| h.trim().to_ascii_lowercase())
                })?
            }
        };
        if sha256.len() != 64 || !sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None; // never install something we cannot verify
        }
        Some(Asset { name, url, size: a["size"].as_u64().unwrap_or(0), sha256 })
    });
    Ok(Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes: tidy_notes(v["body"].as_str().unwrap_or_default()),
        page: v["html_url"].as_str().unwrap_or_default().to_string(),
        date: v["published_at"].as_str().unwrap_or_default().chars().take(10).collect(),
        asset,
    }))
}

/// Release notes as plain text: no markdown markers, no HTML comments, no "Full Changelog" link.
fn tidy_notes(md: &str) -> String {
    let mut out = Vec::new();
    let mut in_comment = false;
    for line in md.lines() {
        let l = line.trim_end();
        if in_comment || l.trim_start().starts_with("<!--") {
            in_comment = !l.contains("-->");
            continue;
        }
        if l.contains("Full Changelog") {
            continue;
        }
        let t = l.trim_start();
        let t = t.trim_start_matches('#').trim_start();
        let t =
            if let Some(rest) = t.strip_prefix("* ").or_else(|| t.strip_prefix("- ")) { format!("\u{2022} {rest}") } else { t.to_string() };
        out.push(t.replace("**", "").replace('`', ""));
    }
    let text = out.join("\n");
    let text = text.trim();
    if text.is_empty() {
        "No release notes.".into()
    } else {
        text.to_string()
    }
}

fn download_dir() -> PathBuf {
    std::env::temp_dir().join("QuickFind-update")
}

/// Download to a temp file, hashing as it goes; keep it only if size and SHA-256 match.
fn fetch_asset(asset: &Asset, mut progress: impl FnMut(u64)) -> Result<PathBuf, String> {
    let dir = download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    // The name comes from GitHub; keep only its last path part.
    let safe = Path::new(&asset.name).file_name().ok_or("Bad file name")?.to_owned();
    let dest = dir.join(&safe);
    let part = dir.join(format!("{}.part", safe.to_string_lossy()));
    let mut file = std::fs::File::create(&part).map_err(|e| format!("Cannot write {}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut got = 0u64;
    let r = http::get(&asset.url, "application/octet-stream", |chunk| {
        file.write_all(chunk).map_err(|e| format!("Cannot write the download: {e}"))?;
        hasher.update(chunk);
        got += chunk.len() as u64;
        progress(got);
        Ok(())
    });
    drop(file);
    let fail = |e: String| {
        let _ = std::fs::remove_file(&part);
        Err(e)
    };
    if let Err(e) = r {
        return fail(e);
    }
    if asset.size > 0 && got != asset.size {
        return fail(format!("Download incomplete ({got} of {} bytes)", asset.size));
    }
    let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hash != asset.sha256 {
        return fail("The download did not match its published checksum, so it was discarded".into());
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&part, &dest).map_err(|e| format!("Cannot save the download: {e}"))?;
    Ok(dest)
}

/// Installed by the setup program (rather than a portable copy)?
pub fn is_installed() -> bool {
    let Some(dir) = exe_dir() else { return false };
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.starts_with("unins") && n.ends_with(".exe")
            })
        })
        .unwrap_or(false)
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

fn old_exe(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

/// Remove what an earlier update left behind (the replaced .exe, old downloads).
fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe(&exe);
        for _ in 0..10 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500)); // the old process may still be closing
        }
    }
    if let Ok(rd) = std::fs::read_dir(download_dir()) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path()); // a setup that is still running stays
        }
    }
}

/// Start the new version: the silent setup for an installed copy, an .exe swap for a portable one.
fn apply(file: &Path) -> Result<(), String> {
    if is_installed() {
        run_setup(file)
    } else {
        swap_exe(file)
    }
}

#[cfg(windows)]
fn run_setup(setup: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // Keep the install scope of the current copy (Program Files = all users).
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().to_ascii_lowercase();
    let all_users = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .any(|p| !p.is_empty() && exe.starts_with(&p.to_ascii_lowercase()));
    let scope = if all_users { "/ALLUSERS" } else { "/CURRENTUSER" };
    // /relaunch=1 makes the setup start QuickFind again when it is done (see installer\QuickFind.iss).
    let params = format!("/SILENT /SP- /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS {scope} /relaunch=1");
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file, args) = (wide("open"), wide(&setup.to_string_lossy()), wide(&params));
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), args.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as usize > 32 {
        Ok(())
    } else {
        Err("The update was cancelled or the setup could not start".into())
    }
}

/// Is the program in Program Files without our setup next to it (an MSI or another
/// deployment tool put it there)? Then IT installs updates, and the copy never replaces itself.
pub fn managed_location() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.to_string_lossy().to_ascii_lowercase();
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .any(|p| !p.is_empty() && exe.starts_with(&p.to_ascii_lowercase()))
}

/// Windows lets a running .exe be renamed: move it aside, put the new one in its place, start it.
#[cfg(windows)]
fn swap_exe(new: &Path) -> Result<(), String> {
    if managed_location() {
        return Err("QuickFind was installed for everyone on this PC, so updates come from your organization's deployment tool.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = old_exe(&exe);
    let staged = exe.with_extension("exe.new");
    let denied =
        |e: std::io::Error| format!("Cannot replace {} ({e}). Download the new version from the release page instead.", exe.display());
    // Copy next to the program first (the temp folder may be on another drive).
    std::fs::copy(new, &staged).map_err(denied)?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(&exe, &old) {
        let _ = std::fs::remove_file(&staged);
        return Err(denied(e));
    }
    if let Err(e) = std::fs::rename(&staged, &exe) {
        let _ = std::fs::rename(&old, &exe); // put the working copy back
        let _ = std::fs::remove_file(&staged);
        return Err(denied(e));
    }
    if let Err(e) = std::process::Command::new(&exe).arg("--updated").spawn() {
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("The new version did not start: {e}"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn run_setup(_: &Path) -> Result<(), String> {
    Err("Updates are installed on Windows only".into())
}

#[cfg(not(windows))]
fn swap_exe(_: &Path) -> Result<(), String> {
    Err("Updates are installed on Windows only".into())
}

/// After an update the new copy starts while the old one may still be exiting:
/// wait (up to `limit`) for the old copy's single-instance mutex to go away.
pub fn wait_for_previous_exit(limit: Duration) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::OpenMutexW;
        const SYNCHRONIZE: u32 = 0x0010_0000;
        let name: Vec<u16> = "QuickFind.SingleInstance".encode_utf16().chain([0]).collect();
        let until = std::time::Instant::now() + limit;
        while std::time::Instant::now() < until {
            let h = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                return;
            }
            CloseHandle(h);
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    #[cfg(not(windows))]
    let _ = limit;
}

/// Minimal HTTPS GET over WinHTTP (system proxy, system certificates, redirects followed).
mod http {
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

    #[cfg(not(windows))]
    pub fn get(_url: &str, _accept: &str, _sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
        Err("Update checks are available on Windows only".into())
    }

    #[cfg(windows)]
    pub fn get(url: &str, accept: &str, mut sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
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
                12007 | 12029 => "No internet connection (GitHub could not be reached)".into(),
                12175 | 12045 | 12169 => "The secure connection to GitHub failed".into(),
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
                return Err("Bad update address".into());
            }
            if uc.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
                return Err("Updates are only fetched over HTTPS".into());
            }
            let host: Vec<u16> =
                std::slice::from_raw_parts(uc.lpszHostName, uc.dwHostNameLength as usize).iter().copied().chain([0]).collect();
            let path_len = (uc.dwUrlPathLength + uc.dwExtraInfoLength) as usize;
            let path: Vec<u16> = if path_len == 0 {
                wide("/")
            } else {
                std::slice::from_raw_parts(uc.lpszUrlPath, path_len).iter().copied().chain([0]).collect()
            };

            let agent = wide(&format!("QuickFind-Updater/{}", super::CURRENT));
            let mut session =
                Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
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
            let verb = wide("GET");
            let req = Handle(WinHttpOpenRequest(
                connect.0,
                verb.as_ptr(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ));
            if req.0.is_null() {
                return Err(last_error());
            }
            let headers = wide(&format!("Accept: {accept}\r\nX-GitHub-Api-Version: 2022-11-28\r\n"));
            if WinHttpSendRequest(req.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) == 0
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
                403 | 429 => return Err("GitHub is limiting requests right now; try again later".into()),
                c => return Err(format!("GitHub answered HTTP {c}")),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_and_newer_versions() {
        assert!(wanted("v0.4.0", "0.3.0", None));
        assert!(!wanted("v0.3.0", "0.3.0", None));
        assert!(wanted("v0.3.1", "0.4.0", Some("0.3.1")), "a pin may move a copy back");
        assert!(!wanted("v0.5.0", "0.4.0", Some("0.4.0")), "nothing else is offered while pinned");
        assert!(wanted("v0.5.0", "0.4.0", Some(" ")), "an empty pin is no pin");
    }

    #[test]
    fn download_hosts() {
        let gh = default_feed();
        assert!(allowed_download("https://github.com/o/r/releases/download/v1/QuickFind.exe", &gh));
        assert!(!allowed_download("https://evil.example/QuickFind.exe", &gh));
        let feed = "https://updates.corp.example/quickfind/latest.json";
        assert_eq!(host(feed), "updates.corp.example");
        assert!(allowed_download("https://updates.corp.example/files/QuickFind.exe", feed));
        assert!(!allowed_download("https://other.corp.example/QuickFind.exe", feed));
        assert!(!allowed_download("http://updates.corp.example/QuickFind.exe", feed));
    }

    #[test]
    fn versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer("garbage", "0.1.0"));
        assert!(!is_newer("v0.10.0", "0.10.0"));
        assert!(is_newer("v0.10.0", "0.9.0"));
    }

    #[test]
    fn notes() {
        let md = "<!-- Release notes generated -->\n## What's Changed\n* Faster **search** by @x\n\n**Full Changelog**: https://x";
        assert_eq!(tidy_notes(md), "What's Changed\n\u{2022} Faster search by @x");
        assert_eq!(tidy_notes(""), "No release notes.");
    }
}
