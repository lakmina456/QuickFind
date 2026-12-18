//! macOS and Linux: one root with skipped mounts, the system's data folder, `open` / `xdg-open`.

use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub const APP_DIR: &str = "QuickFind";
#[cfg(not(target_os = "macos"))]
pub const APP_DIR: &str = "quickfind";

/// File systems that hold no user files and are skipped as roots.
const VIRTUAL_FS: &[&str] = &[
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "tmpfs",
    "cgroup",
    "cgroup2",
    "securityfs",
    "pstore",
    "debugfs",
    "tracefs",
    "configfs",
    "fusectl",
    "mqueue",
    "hugetlbfs",
    "bpf",
    "autofs",
    "overlay",
    "squashfs",
    "nsfs",
    "binfmt_misc",
    "efivarfs",
    "ramfs",
    "rpc_pipefs",
    "devfs",
    "fdescfs",
];
const NETWORK_FS: &[&str] = &["nfs", "nfs4", "cifs", "smbfs", "smb3", "sshfs", "fuse.sshfs", "afpfs", "webdav"];

static SKIP: parking_lot::RwLock<Vec<String>> = parking_lot::RwLock::new(Vec::new());

/// Folders to index. The walk starts at "/" and reaches every mounted disk from there;
/// virtual file systems, and network or removable ones unless `extra` is set, are skipped.
pub fn roots(extra: bool) -> Vec<String> {
    let text = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    *SKIP.write() = skipped_mounts(&text, extra);
    vec!["/".to_string()]
}

/// True for a folder the walk should list but not enter.
pub fn skip_dir(path: &str) -> bool {
    matches!(path, "/proc" | "/sys" | "/dev" | "/run") || SKIP.read().iter().any(|m| m == path)
}

/// Mount points from /proc/mounts text that the walk should not enter.
pub fn skipped_mounts(text: &str, extra: bool) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut f = line.split_whitespace();
        let (Some(_dev), Some(mount), Some(fs)) = (f.next(), f.next(), f.next()) else { continue };
        if mount == "/" {
            continue;
        }
        let mount = mount.replace("\\040", " ");
        let removable = mount.starts_with("/media/") || mount.starts_with("/run/media/") || mount.starts_with("/mnt/");
        if VIRTUAL_FS.contains(&fs) || (!extra && (NETWORK_FS.contains(&fs) || removable)) {
            out.push(mount);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The per-user folder that holds QuickFind's own folder.
pub fn data_base() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library").join("Application Support"));
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".local").join("share")))
}

fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Nothing to do outside Windows.
pub fn trim_working_set() {}

pub fn open(path: &str) {
    let _ = std::process::Command::new(opener()).arg(path).spawn();
}

/// No elevation prompt on these systems; open normally.
pub fn open_as_admin(path: &str) {
    open(path);
}

/// Show the item in its folder (selected, where the file manager allows it).
pub fn open_path(path: &str) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    } else if let Some(p) = std::path::Path::new(path).parent() {
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
}

/// True on macOS when the app lacks Full Disk Access, so Mail, Messages, Safari and other
/// protected folders would be missing from the index. The system's own privacy database is
/// readable only with that permission, which makes it a reliable test. Always false elsewhere.
pub fn needs_full_disk_access() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    matches!(
        std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db"),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied
    )
}

/// Open System Settings at Privacy & Security > Full Disk Access (macOS only).
pub fn open_full_disk_settings() {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles").spawn();
    }
}

/// The monitor under the mouse is not known here; the launcher opens where the window was.
pub fn cursor_work_area() -> Option<[i32; 4]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "/dev/sda1 / ext4 rw 0 0\nproc /proc proc rw 0 0\ntmpfs /run tmpfs rw 0 0\n\
/dev/sdb1 /media/me/USB\\040Stick vfat rw 0 0\nserver:/share /net/share nfs4 rw 0 0\n/dev/sda2 /home ext4 rw 0 0\n";

    #[test]
    fn mount_points() {
        assert_eq!(skipped_mounts(MOUNTS, false), vec!["/media/me/USB Stick", "/net/share", "/proc", "/run"]);
        assert_eq!(skipped_mounts(MOUNTS, true), vec!["/proc", "/run"]);
        assert_eq!(roots(false), vec!["/"]);
        assert!(skip_dir("/proc") && !skip_dir("/home"));
    }
}
