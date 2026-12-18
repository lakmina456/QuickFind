//! Catch up on changes made while QuickFind was closed by reading the NTFS change journal (USN
//! journal) instead of walking every drive again. It needs administrator rights to open the
//! volume, so it only works when QuickFind runs elevated; any problem (no rights, not NTFS, the
//! journal was reset or has wrapped past the saved point, too many changes) means the normal full
//! walk runs instead.
//!
//! The saved point is the journal position from the previous save, not the current one, so
//! changes the watcher had not applied yet are read again rather than missed.

// The journal exists only on Windows; elsewhere only the tests use the reading code.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{BTreeSet, HashSet};

/// Above this many changed folders, walking the drives again is quicker.
const MAX_FOLDERS: usize = 20_000;

/// Where a drive's journal stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub drive: char,
    pub journal: u64,
    pub next: i64,
}

fn store_path() -> std::path::PathBuf {
    crate::platform::data_dir().join("journal.txt")
}

pub fn load_marks() -> Vec<Mark> {
    std::fs::read_to_string(store_path()).map(|t| parse_marks(&t)).unwrap_or_default()
}

pub fn save_marks(marks: &[Mark]) {
    let text: String = marks.iter().map(|m| format!("{} {} {}\n", m.drive, m.journal, m.next)).collect();
    if let Err(e) = std::fs::write(store_path(), text) {
        crate::applog::warn(format!("journal position not saved: {e}"));
    }
}

pub fn parse_marks(text: &str) -> Vec<Mark> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            let drive = p.next()?.chars().next()?.to_ascii_uppercase();
            Some(Mark { drive, journal: p.next()?.parse().ok()?, next: p.next()?.parse().ok()? })
        })
        .collect()
}

/// The drive letter of a root such as "C:" or "C:\", if it is a whole drive.
pub fn drive_of(root: &str) -> Option<char> {
    let r = root.trim_end_matches(['\\', '/']);
    let mut c = r.chars();
    let (l, colon) = (c.next()?, c.next()?);
    (colon == ':' && c.next().is_none() && l.is_ascii_alphabetic()).then(|| l.to_ascii_uppercase())
}

/// One change record: the file's parent folder, the file itself, and whether it is a folder.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub parent: u64,
    pub file: u64,
    pub is_dir: bool,
}

/// Read the output of FSCTL_READ_USN_JOURNAL: the next position, then USN_RECORD_V2 records.
pub fn parse_records(buf: &[u8]) -> Option<(i64, Vec<Change>)> {
    let next = i64::from_le_bytes(buf.get(..8)?.try_into().ok()?);
    let mut out = Vec::new();
    let mut at = 8;
    while at + 60 <= buf.len() {
        let len = u32::from_le_bytes(buf[at..at + 4].try_into().ok()?) as usize;
        if len < 60 || at + len > buf.len() {
            break;
        }
        let major = u16::from_le_bytes(buf[at + 4..at + 6].try_into().ok()?);
        if major == 2 {
            let file = u64::from_le_bytes(buf[at + 8..at + 16].try_into().ok()?);
            let parent = u64::from_le_bytes(buf[at + 16..at + 24].try_into().ok()?);
            let attrs = u32::from_le_bytes(buf[at + 52..at + 56].try_into().ok()?);
            out.push(Change { parent, file, is_dir: attrs & 0x10 != 0 });
        }
        at += len;
    }
    Some((next, out))
}

/// Folders to read again for these changes: each changed item's folder, and each changed folder
/// itself, as file numbers.
pub fn folders_to_read(changes: &[Change]) -> HashSet<u64> {
    let mut set = HashSet::new();
    for c in changes {
        set.insert(c.parent);
        if c.is_dir {
            set.insert(c.file);
        }
    }
    set
}

/// Drop folders that sit inside another folder in the list (reading the outer one covers them).
pub fn outermost(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let sorted: BTreeSet<String> = paths.into_iter().collect();
    let mut out: Vec<String> = Vec::new();
    for p in sorted {
        let inside = out.last().is_some_and(|o| {
            let o = o.trim_end_matches(['\\', '/']);
            p.len() > o.len() && p[..o.len()].eq_ignore_ascii_case(o) && p[o.len()..].starts_with(['\\', '/'])
        });
        if !inside {
            out.push(p);
        }
    }
    out
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileIdType, GetFinalPathNameByHandleW, OpenFileById, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_DESCRIPTOR,
        FILE_ID_DESCRIPTOR_0, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, VOLUME_NAME_DOS,
    };
    use windows_sys::Win32::System::Ioctl::{
        FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL, READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    pub struct Volume(HANDLE);

    impl Drop for Volume {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    impl Volume {
        /// Opening a volume needs administrator rights; without them this is None.
        pub fn open(drive: char) -> Option<Volume> {
            let name: Vec<u16> = format!("\\\\.\\{drive}:").encode_utf16().chain([0]).collect();
            let h = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            (h != INVALID_HANDLE_VALUE && !h.is_null()).then_some(Volume(h))
        }

        pub fn query(&self) -> Option<USN_JOURNAL_DATA_V0> {
            let mut data: USN_JOURNAL_DATA_V0 = unsafe { std::mem::zeroed() };
            let mut got = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    self.0,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null(),
                    0,
                    &mut data as *mut _ as *mut _,
                    std::mem::size_of::<USN_JOURNAL_DATA_V0>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                )
            };
            (ok != 0).then_some(data)
        }

        /// Changes from `start` up to `end`, or None if the journal can't be read or holds too many.
        pub fn changes(&self, journal: u64, start: i64, end: i64) -> Option<HashSet<u64>> {
            let mut folders = HashSet::new();
            let mut pos = start;
            let mut buf = vec![0u8; 256 * 1024];
            while pos < end {
                let req = READ_USN_JOURNAL_DATA_V0 {
                    StartUsn: pos,
                    ReasonMask: 0xFFFF_FFFF,
                    ReturnOnlyOnClose: 0,
                    Timeout: 0,
                    BytesToWaitFor: 0,
                    UsnJournalID: journal,
                };
                let mut got = 0u32;
                let ok = unsafe {
                    DeviceIoControl(
                        self.0,
                        FSCTL_READ_USN_JOURNAL,
                        &req as *const _ as *const _,
                        std::mem::size_of::<READ_USN_JOURNAL_DATA_V0>() as u32,
                        buf.as_mut_ptr() as *mut _,
                        buf.len() as u32,
                        &mut got,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return None;
                }
                let (next, recs) = parse_records(&buf[..got as usize])?;
                folders.extend(folders_to_read(&recs));
                if folders.len() > MAX_FOLDERS {
                    return None;
                }
                if next <= pos || recs.is_empty() {
                    break;
                }
                pos = next;
            }
            Some(folders)
        }

        /// The current path of a file number, or None if it no longer exists.
        pub fn path_of(&self, id: u64) -> Option<String> {
            let desc = FILE_ID_DESCRIPTOR {
                dwSize: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32,
                Type: FileIdType,
                Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id as i64 },
            };
            unsafe {
                let h = OpenFileById(
                    self.0,
                    &desc,
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    FILE_FLAG_BACKUP_SEMANTICS,
                );
                if h == INVALID_HANDLE_VALUE || h.is_null() {
                    return None;
                }
                let mut buf = vec![0u16; 1024];
                let n = GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), buf.len() as u32, VOLUME_NAME_DOS) as usize;
                CloseHandle(h);
                if n == 0 || n >= buf.len() {
                    return None;
                }
                let p = String::from_utf16_lossy(&buf[..n]);
                Some(p.strip_prefix(r"\\?\").unwrap_or(&p).to_string())
            }
        }
    }
}

/// Where each drive's journal stands now (only drives that can be read).
pub fn current_marks(roots: &[String]) -> Vec<Mark> {
    #[cfg(windows)]
    {
        roots
            .iter()
            .filter_map(|r| drive_of(r))
            .filter_map(|d| {
                let j = win::Volume::open(d)?.query()?;
                Some(Mark { drive: d, journal: j.UsnJournalID, next: j.NextUsn })
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        let _ = roots;
        Vec::new()
    }
}

/// The folders changed on every root since `saved`, or None if any root can't be caught up this
/// way (then walk the drives as usual).
pub fn changed_folders(roots: &[String], saved: &[Mark]) -> Option<Vec<String>> {
    #[cfg(windows)]
    {
        let mut paths = Vec::new();
        for r in roots {
            let d = drive_of(r)?;
            let m = saved.iter().find(|m| m.drive == d)?;
            let vol = win::Volume::open(d)?;
            let j = vol.query()?;
            if j.UsnJournalID != m.journal || m.next < j.FirstUsn || m.next > j.NextUsn {
                return None;
            }
            for id in vol.changes(m.journal, m.next, j.NextUsn)? {
                if let Some(p) = vol.path_of(id) {
                    paths.push(p);
                }
            }
        }
        Some(outermost(paths))
    }
    #[cfg(not(windows))]
    {
        let _ = (roots, saved);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(file: u64, parent: u64, attrs: u32) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[..4].copy_from_slice(&64u32.to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&file.to_le_bytes());
        r[16..24].copy_from_slice(&parent.to_le_bytes());
        r[52..56].copy_from_slice(&attrs.to_le_bytes());
        r
    }

    #[test]
    fn records_are_read() {
        let mut buf = 777i64.to_le_bytes().to_vec();
        buf.extend(record(10, 5, 0x20));
        buf.extend(record(11, 5, 0x10));
        let (next, recs) = parse_records(&buf).unwrap();
        assert_eq!(next, 777);
        assert_eq!(recs, vec![Change { parent: 5, file: 10, is_dir: false }, Change { parent: 5, file: 11, is_dir: true }]);
        assert_eq!(folders_to_read(&recs), [5u64, 11].into_iter().collect());
        // A cut-off record at the end is ignored.
        buf.extend_from_slice(&[1, 2, 3]);
        assert_eq!(parse_records(&buf).unwrap().1.len(), 2);
    }

    #[test]
    fn marks_survive_a_save() {
        let m = parse_marks("C 42 1000\nd 7 99\nbroken\n");
        assert_eq!(m, vec![Mark { drive: 'C', journal: 42, next: 1000 }, Mark { drive: 'D', journal: 7, next: 99 }]);
    }

    #[test]
    fn only_whole_drives_and_outer_folders() {
        assert_eq!(drive_of("c:\\"), Some('C'));
        assert_eq!(drive_of("D:"), Some('D'));
        assert_eq!(drive_of("C:\\Users"), None);
        let o = outermost(["C:\\a\\b".to_string(), "C:\\a".into(), "C:\\ab".into(), "C:\\a\\b\\c".into()]);
        assert_eq!(o, vec!["C:\\a".to_string(), "C:\\ab".into()]);
    }
}
