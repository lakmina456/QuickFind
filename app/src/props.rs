//! File details from the Windows property system: picture and video size, length, artist, album,
//! author and title. Used by the width:, height:, dimensions:, duration:, artist:, album:,
//! author: and title: search words and by the inspector. Reading them opens the file, so search
//! does it last, on what the other words left, and keeps what it read.

use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props {
    pub width: u32,
    pub height: u32,
    /// Length of a song or video in seconds.
    pub duration: u64,
    pub artist: String,
    pub album: String,
    pub author: String,
    pub title: String,
}

impl Props {
    /// Rows for the inspector, leaving out what the file doesn't have.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if self.width > 0 && self.height > 0 {
            out.push(("Dimensions", format!("{} \u{d7} {}", self.width, self.height)));
        }
        if self.duration > 0 {
            out.push(("Length", format_duration(self.duration)));
        }
        for (label, v) in [("Title", &self.title), ("Artist", &self.artist), ("Album", &self.album), ("Author", &self.author)] {
            if !v.is_empty() {
                out.push((label, v.clone()));
            }
        }
        out
    }
}

pub fn format_duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Extensions worth asking: pictures, sound, video and documents. Anything else has none of these.
pub fn has_props(ext: &str) -> bool {
    const EXTS: &[&str] = &[
        "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "heic", "heif", "webp", "dng", "cr2", "nef", "arw", "mp3", "m4a", "flac", "wav",
        "wma", "aac", "ogg", "opus", "mp4", "m4v", "mov", "mkv", "avi", "wmv", "webm", "docx", "doc", "xlsx", "xls", "pptx", "ppt", "pdf",
    ];
    EXTS.iter().any(|x| x.eq_ignore_ascii_case(ext))
}

const CACHE_MAX: usize = 50_000;

thread_local! {
    static CACHE: RefCell<HashMap<(String, u64), Option<Props>>> = RefCell::new(HashMap::new());
}

/// The details of `path`, read once per file and modification time on each thread.
pub fn cached(path: &str, mtime: u64) -> Option<Props> {
    let key = (path.to_string(), mtime);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let got = read(path);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_MAX {
            c.clear();
        }
        c.insert(key, got.clone());
    });
    got
}

#[cfg(windows)]
pub fn read(path: &str) -> Option<Props> {
    use windows::core::{GUID, HSTRING, PROPVARIANT};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_DEFAULT, PROPERTYKEY};

    thread_local!(static COM: () = unsafe {
        // Already set up on this thread (for example by the window) is fine too.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    });
    COM.with(|_| ());

    // Property keys from the Windows SDK's propkey.h.
    const IMAGE: GUID = GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03);
    const VIDEO: GUID = GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03);
    const MEDIA: GUID = GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03);
    const MUSIC: GUID = GUID::from_u128(0x56a3372e_ce9c_11d2_9f0e_006097c686f6);
    const SUMMARY: GUID = GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9);
    let key = |fmtid: GUID, pid: u32| PROPERTYKEY { fmtid, pid };

    let store: IPropertyStore = unsafe { SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT) }.ok()?;
    let get = |k: PROPERTYKEY| -> Option<PROPVARIANT> { unsafe { store.GetValue(&k) }.ok().filter(|v| !v.is_empty()) };
    let num = |k: PROPERTYKEY| get(k).and_then(|v| u64::try_from(&v).ok()).unwrap_or(0);
    let text = |k: PROPERTYKEY| get(k).map(|v| v.to_string().trim().to_string()).unwrap_or_default();

    let mut width = num(key(IMAGE, 3)) as u32;
    let mut height = num(key(IMAGE, 4)) as u32;
    if width == 0 || height == 0 {
        width = num(key(VIDEO, 3)) as u32;
        height = num(key(VIDEO, 4)) as u32;
    }
    Some(Props {
        width,
        height,
        // System.Media.Duration is in 100-nanosecond units.
        duration: num(key(MEDIA, 3)) / 10_000_000,
        artist: text(key(MUSIC, 2)),
        album: text(key(MUSIC, 4)),
        author: text(key(SUMMARY, 4)),
        title: text(key(SUMMARY, 2)),
    })
}

#[cfg(not(windows))]
pub fn read(_path: &str) -> Option<Props> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_like_a_player() {
        assert_eq!(format_duration(59), "0:59");
        assert_eq!(format_duration(3 * 60 + 7), "3:07");
        assert_eq!(format_duration(3600 + 2 * 60 + 3), "1:02:03");
    }

    #[test]
    fn only_details_the_file_has_are_shown() {
        let p = Props { width: 1920, height: 1080, artist: "Nina".into(), ..Props::default() };
        let rows = p.rows();
        assert_eq!(rows, vec![("Dimensions", "1920 \u{d7} 1080".to_string()), ("Artist", "Nina".to_string())]);
    }
}
