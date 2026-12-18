//! The in-memory file index: every file and folder on the indexed drives.

use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;

pub const NONE: u32 = u32::MAX;
pub const NO_SIZE: u64 = u64::MAX;
pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE: u32 = 0x400;

/// One file or folder. Its name lives in the index's shared name block.
#[derive(Clone)]
pub struct Entry {
    pub name_off: u32,
    pub name_len: u16,
    /// Lower-case name with accents removed (often the same bytes as the name).
    pub fold_len: u16,
    pub fold_off: u32,
    /// Folder (path id) this entry lives in, or NONE for drive roots.
    pub dir: u32,
    /// Path id of this entry when it is a folder.
    pub self_dir: u32,
    pub size: u64,
    /// Modified and created times in whole seconds since 1970 (0: unknown). Kept as 4 bytes each
    /// rather than an 8-byte FILETIME: 8 bytes less per entry, and nothing shown needs finer.
    mtime: u32,
    ctime: u32,
    pub attrs: u32,
    pub children: u32,
    pub deleted: bool,
}

impl Entry {
    /// A new entry whose name (and folded name) are appended to `names`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(names: &mut String, name: &str, dir: u32, self_dir: u32, size: u64, mtime: u64, ctime: u64, attrs: u32) -> Entry {
        let name_off = names.len() as u32;
        let name = &name[..name.len().min(u16::MAX as usize)];
        names.push_str(name);
        let folded = fold(name);
        let (fold_off, fold_len) = if folded == name {
            (name_off, name.len())
        } else {
            let off = names.len() as u32;
            names.push_str(&folded);
            (off, folded.len().min(u16::MAX as usize))
        };
        Entry {
            name_off,
            name_len: name.len() as u16,
            fold_off,
            fold_len: fold_len as u16,
            dir,
            self_dir,
            size,
            mtime: to_secs(mtime),
            ctime: to_secs(ctime),
            attrs,
            children: 0,
            deleted: false,
        }
    }
    /// Modified time as a FILETIME (100 ns ticks since 1601), to the second; 0 when unknown.
    pub fn mtime(&self) -> u64 {
        from_secs(self.mtime)
    }
    /// Created time as a FILETIME, to the second; 0 when unknown.
    pub fn ctime(&self) -> u64 {
        from_secs(self.ctime)
    }
    pub fn set_times(&mut self, mtime: u64, ctime: u64) {
        self.mtime = to_secs(mtime);
        self.ctime = to_secs(ctime);
    }
    pub fn is_dir(&self) -> bool {
        self.self_dir != NONE || self.attrs & ATTR_DIRECTORY != 0
    }
    /// Shift name offsets after moving a local name block into the index's.
    pub fn rebase(&mut self, by: u32) {
        self.name_off += by;
        self.fold_off += by;
    }
}

/// Seconds between 1601-01-01 (FILETIME's start) and 1970-01-01.
const UNIX_FROM_1601: u64 = 11_644_473_600;

/// FILETIME to seconds since 1970, 0 for unknown; earlier times become 1970, later than 2106 the last second.
fn to_secs(ft: u64) -> u32 {
    if ft == 0 {
        return 0;
    }
    (ft / 10_000_000).saturating_sub(UNIX_FROM_1601).clamp(1, u32::MAX as u64) as u32
}

fn from_secs(s: u32) -> u64 {
    if s == 0 {
        0
    } else {
        (s as u64 + UNIX_FROM_1601) * 10_000_000
    }
}

pub fn extension_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(p) if p > 0 => &name[p + 1..],
        _ => "",
    }
}

#[derive(Clone, Default)]
pub struct Dir {
    pub path: Box<str>,
    pub fold: Box<str>,
    pub entry: u32,
}

#[derive(Default)]
pub struct Index {
    pub entries: Vec<Entry>,
    /// Every entry's name (and folded name) back to back.
    pub names: String,
    pub dirs: Vec<Dir>,
    /// Bumped whenever entries change.
    pub generation: u64,
    /// Bumped whenever the whole index is replaced (ids become invalid).
    pub epoch: u64,
    pub ready: bool,
}

impl Index {
    pub fn name(&self, e: &Entry) -> &str {
        let s = e.name_off as usize;
        &self.names[s..s + e.name_len as usize]
    }
    pub fn fold(&self, e: &Entry) -> &str {
        let s = e.fold_off as usize;
        &self.names[s..s + e.fold_len as usize]
    }
    pub fn extension(&self, e: &Entry) -> &str {
        if e.is_dir() {
            ""
        } else {
            extension_of(self.name(e))
        }
    }
    /// Give an entry a new name (the old bytes stay unused in the block).
    pub fn rename(&mut self, i: usize, name: &str) {
        let mut tmp = Entry::new(&mut self.names, name, 0, 0, 0, 0, 0, 0);
        let e = &mut self.entries[i];
        std::mem::swap(&mut e.name_off, &mut tmp.name_off);
        std::mem::swap(&mut e.name_len, &mut tmp.name_len);
        std::mem::swap(&mut e.fold_off, &mut tmp.fold_off);
        std::mem::swap(&mut e.fold_len, &mut tmp.fold_len);
    }
    pub fn dir_path(&self, e: &Entry) -> &str {
        if e.dir == NONE {
            return "";
        }
        self.dirs.get(e.dir as usize).map(|d| &*d.path).unwrap_or("")
    }
    pub fn dir_fold(&self, e: &Entry) -> &str {
        if e.dir == NONE {
            return "";
        }
        self.dirs.get(e.dir as usize).map(|d| &*d.fold).unwrap_or("")
    }
    pub fn full_path(&self, e: &Entry) -> String {
        join(self.dir_path(e), self.name(e))
    }
    pub fn set_dir(&mut self, id: u32, path: String) {
        let i = id as usize;
        if self.dirs.len() <= i {
            self.dirs.resize(i + 1, Dir { entry: NONE, ..Default::default() });
        }
        let fold = fold(&path).into_boxed_str();
        self.dirs[i].path = path.into_boxed_str();
        self.dirs[i].fold = fold;
    }
    /// Link folder records to their entries and count children.
    pub fn finalize(&mut self) {
        for d in self.dirs.iter_mut() {
            d.entry = NONE;
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.self_dir != NONE && (e.self_dir as usize) < self.dirs.len() {
                self.dirs[e.self_dir as usize].entry = i as u32;
            }
        }
        let mut counts = vec![0u32; self.dirs.len()];
        for e in self.entries.iter().filter(|e| !e.deleted) {
            if e.dir != NONE && (e.dir as usize) < counts.len() {
                counts[e.dir as usize] += 1;
            }
        }
        for e in self.entries.iter_mut() {
            if e.self_dir != NONE {
                e.children = counts.get(e.self_dir as usize).copied().unwrap_or(0);
            }
        }
        // Folder totals: files add to their folder, folders to their parent (parents have lower ids).
        let mut sizes = vec![0u64; self.dirs.len()];
        for e in self.entries.iter().filter(|e| !e.deleted && !e.is_dir() && e.size != NO_SIZE) {
            if e.dir != NONE && (e.dir as usize) < sizes.len() {
                sizes[e.dir as usize] += e.size;
            }
        }
        for d in (0..self.dirs.len()).rev() {
            let en = self.dirs[d].entry;
            if en == NONE {
                continue;
            }
            let p = self.entries[en as usize].dir;
            if p != NONE && (p as usize) < d {
                sizes[p as usize] += sizes[d];
            }
        }
        for e in self.entries.iter_mut() {
            if e.self_dir != NONE && (e.self_dir as usize) < sizes.len() {
                e.size = sizes[e.self_dir as usize];
            }
        }
        self.generation += 1;
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else if dir.ends_with(crate::platform::SEP) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{}{name}", crate::platform::SEP)
    }
}

/// Lower-case and strip common accents ("Café" -> "cafe").
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            for l in c.to_lowercase() {
                out.push(strip_accent(l));
            }
        }
    }
    out
}

/// Strip accents but keep case.
pub fn strip_accents(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii() {
                c
            } else if c.is_uppercase() {
                let l: String = c.to_lowercase().collect();
                let b = l.chars().next().map(strip_accent).unwrap_or(c);
                b.to_uppercase().next().unwrap_or(c)
            } else {
                strip_accent(c)
            }
        })
        .collect()
}

pub fn strip_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

// ---------------------------------------------------------------- cache file
//
// index.bin layout (version 2):
//   "QFIX0002", folder count u32, folder paths, entry count u32, entries,
//   then a SHA-256 of every byte before it. Version 1 files ("QFIX0001",
//   no checksum) still load. Anything that fails the checks is renamed to
//   index.bad and the index is rebuilt from disk, with a notice.

const MAGIC_V1: &[u8; 8] = b"QFIX0001";
const MAGIC: &[u8; 8] = b"QFIX0002";
/// Smallest possible entry record: 4+4+8+8+8+4+1 bytes plus a 2-byte name length.
const MIN_ENTRY: u64 = 39;

/// Set when the saved index was damaged and had to be set aside (shown once in the UI).
pub static DAMAGED_NOTICE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn cache_path() -> PathBuf {
    crate::platform::data_dir().join("index.bin")
}

/// Writes through to `inner` and hashes every byte.
struct HashWriter<W: Write> {
    inner: W,
    hash: sha2::Sha256,
}

impl<W: Write> Write for HashWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use sha2::Digest;
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Reads from `inner` and hashes every byte read.
struct HashReader<R: Read> {
    inner: R,
    hash: sha2::Sha256,
}

impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use sha2::Digest;
        let n = self.inner.read(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
}

pub fn save(index: &Index) -> std::io::Result<()> {
    save_to(index, &cache_path())
}

pub fn save_to(index: &Index, path: &std::path::Path) -> std::io::Result<()> {
    use sha2::Digest;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let file = BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
        let mut w = HashWriter { inner: file, hash: sha2::Sha256::new() };
        w.write_all(MAGIC)?;
        w.write_all(&(index.dirs.len() as u32).to_le_bytes())?;
        for d in &index.dirs {
            write_str(&mut w, &d.path)?;
        }
        // Written in name order, so the next start's name sort finds it already sorted.
        let mut live: Vec<&Entry> = index.entries.iter().filter(|e| !e.deleted).collect();
        {
            use rayon::prelude::*;
            live.par_sort_unstable_by(|a, b| index.fold(a).cmp(index.fold(b)).then_with(|| index.name(a).cmp(index.name(b))));
        }
        w.write_all(&(live.len() as u32).to_le_bytes())?;
        for e in live {
            w.write_all(&e.dir.to_le_bytes())?;
            w.write_all(&e.self_dir.to_le_bytes())?;
            w.write_all(&e.size.to_le_bytes())?;
            w.write_all(&e.mtime().to_le_bytes())?;
            w.write_all(&e.ctime().to_le_bytes())?;
            w.write_all(&e.attrs.to_le_bytes())?;
            w.write_all(&[0u8])?;
            write_str(&mut w, index.name(e))?;
        }
        let digest = w.hash.finalize();
        let mut file = w.inner;
        file.write_all(&digest)?;
        file.flush()?;
        file.get_ref().sync_all()?;
    }
    std::fs::rename(tmp, path)
}

fn write_str(w: &mut impl Write, s: &str) -> std::io::Result<()> {
    let b = s.as_bytes();
    let mut n = b.len().min(u16::MAX as usize);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    w.write_all(&(n as u16).to_le_bytes())?;
    w.write_all(&b[..n])
}

/// Load the saved index. A missing file returns None quietly; a damaged one is
/// renamed to index.bad, logged, flagged for the UI, and None is returned so
/// the caller rebuilds.
pub fn load() -> Option<Index> {
    let path = cache_path();
    if !path.exists() {
        return None;
    }
    match load_from(&path) {
        Ok(i) => Some(i),
        Err(why) => {
            let bad = path.with_extension("bad");
            let _ = std::fs::remove_file(&bad);
            let _ = std::fs::rename(&path, &bad);
            crate::applog::error(format!("saved index was damaged ({why}); moved to {} and rebuilding", bad.display()));
            DAMAGED_NOTICE.store(true, std::sync::atomic::Ordering::SeqCst);
            None
        }
    }
}

pub fn load_from(path: &std::path::Path) -> Result<Index, String> {
    use sha2::Digest;
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = HashReader { inner: BufReader::with_capacity(1 << 20, f), hash: sha2::Sha256::new() };
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).map_err(|_| "file too short".to_string())?;
    let checked = match &magic {
        m if m == MAGIC => true,
        m if m == MAGIC_V1 => false,
        _ => return Err("unknown file format".into()),
    };
    let short = |what: &str| format!("file ends early in {what}");
    let mut index = Index::default();
    let nd = read_u32(&mut r).ok_or_else(|| short("header"))?;
    if nd as u64 * 2 > len {
        return Err(format!("folder count {nd} is larger than the file"));
    }
    let mut paths = Vec::with_capacity(nd as usize);
    for _ in 0..nd {
        paths.push(read_str(&mut r).ok_or_else(|| short("folders"))?);
    }
    use rayon::prelude::*;
    index.dirs = paths.into_par_iter().map(|p| Dir { fold: fold(&p).into_boxed_str(), path: p.into_boxed_str(), entry: NONE }).collect();
    let ne = read_u32(&mut r).ok_or_else(|| short("header"))?;
    if ne as u64 * MIN_ENTRY > len {
        return Err(format!("entry count {ne} is larger than the file"));
    }
    index.entries.reserve_exact(ne as usize);
    index.names.reserve(ne as usize * 24);
    let in_range = |id: u32| id == NONE || id < nd;
    for n in 0..ne {
        let dir = read_u32(&mut r).ok_or_else(|| short("entries"))?;
        let self_dir = read_u32(&mut r).ok_or_else(|| short("entries"))?;
        let size = read_u64(&mut r).ok_or_else(|| short("entries"))?;
        let mtime = read_u64(&mut r).ok_or_else(|| short("entries"))?;
        let ctime = read_u64(&mut r).ok_or_else(|| short("entries"))?;
        let attrs = read_u32(&mut r).ok_or_else(|| short("entries"))?;
        let mut del = [0u8; 1];
        r.read_exact(&mut del).map_err(|_| short("entries"))?;
        let name = read_str(&mut r).ok_or_else(|| short("entries"))?;
        if !in_range(dir) || !in_range(self_dir) {
            return Err(format!("entry {n} points at folder {dir}/{self_dir}, but there are only {nd}"));
        }
        let mut e = Entry::new(&mut index.names, &name, dir, self_dir, size, mtime, ctime, attrs);
        e.deleted = del[0] != 0;
        index.entries.push(e);
    }
    if checked {
        let expect = r.hash.finalize();
        let mut stored = [0u8; 32];
        r.inner.read_exact(&mut stored).map_err(|_| "checksum missing".to_string())?;
        if stored[..] != expect[..] {
            return Err("checksum does not match".into());
        }
    }
    if index.names.len() > u32::MAX as usize {
        return Err("names too large".into());
    }
    index.names.shrink_to_fit();
    index.finalize();
    index.ready = true;
    Ok(index)
}

fn read_u32(r: &mut impl Read) -> Option<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).ok()?;
    Some(u32::from_le_bytes(b))
}
fn read_u64(r: &mut impl Read) -> Option<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).ok()?;
    Some(u64::from_le_bytes(b))
}
fn read_str(r: &mut impl Read) -> Option<String> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b).ok()?;
    let n = u16::from_le_bytes(b) as usize;
    let mut v = vec![0u8; n];
    r.read_exact(&mut v).ok()?;
    String::from_utf8(v).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn entry_record_stays_small() {
        // 3 million entries at 48 bytes is 144 MB of records; watch this when adding fields.
        assert!(std::mem::size_of::<Entry>() <= 48, "Entry is {} bytes", std::mem::size_of::<Entry>());
    }

    #[test]
    fn times_keep_the_second() {
        let mut names = String::new();
        let ft = 133_500_000_123_456_789; // a date in 2024, with sub-second ticks
        let e = Entry::new(&mut names, "a", NONE, NONE, 1, ft, 0, 0);
        assert_eq!(e.mtime(), ft / 10_000_000 * 10_000_000);
        assert_eq!(e.ctime(), 0, "unknown stays unknown");
        let old = Entry::new(&mut names, "b", NONE, NONE, 1, 5, u64::MAX, 0);
        assert_eq!(old.mtime(), UNIX_FROM_1601 * 10_000_000 + 10_000_000, "before 1970 becomes 1970");
        assert_eq!(old.ctime(), (u32::MAX as u64 + UNIX_FROM_1601) * 10_000_000);
    }

    /// A two-entry index (C:\Docs and a file in it) for tests elsewhere too.
    /// A Windows-style test path in this system's form ("C:\\Docs" is "/Docs" elsewhere).
    pub(crate) fn native(p: &str) -> String {
        if cfg!(windows) {
            p.to_string()
        } else {
            let rest = p.split_once(':').map(|(_, r)| r).unwrap_or(p).replace('\\', "/");
            if rest.is_empty() {
                "/".into()
            } else {
                rest
            }
        }
    }

    pub(crate) fn sample() -> Index {
        let mut idx = Index::default();
        idx.set_dir(0, native("C:\\"));
        idx.set_dir(1, native("C:\\Docs"));
        let docs = Entry::new(&mut idx.names, "Docs", 0, 1, 0, 1, 1, ATTR_DIRECTORY);
        let file = Entry::new(&mut idx.names, "Café report.docx", 1, NONE, 1234, 5, 6, 0x20);
        idx.entries = vec![docs, file];
        idx.finalize();
        idx
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qf-test-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d.join("index.bin")
    }

    #[test]
    fn round_trip() {
        let p = tmp("rt");
        save_to(&sample(), &p).unwrap();
        let back = load_from(&p).unwrap();
        assert_eq!(back.entries.len(), 2);
        let f = back.entries.iter().find(|e| !e.is_dir()).unwrap();
        assert_eq!(back.full_path(f), native("C:\\Docs\\Café report.docx"));
        assert_eq!(f.size, 1234);
    }

    #[test]
    fn damage_is_caught() {
        let p = tmp("dmg");
        save_to(&sample(), &p).unwrap();
        let mut bytes = std::fs::read(&p).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&p, &bytes).unwrap();
        assert!(load_from(&p).is_err());
        // Truncated
        std::fs::write(&p, &bytes[..bytes.len() - 40]).unwrap();
        assert!(load_from(&p).is_err());
        // Garbage
        std::fs::write(&p, b"not an index at all").unwrap();
        assert!(load_from(&p).is_err());
    }

    #[test]
    fn bad_folder_ids_are_rejected() {
        // A version 1 file (no checksum) whose entry points past the folder table.
        let p = tmp("ids");
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC_V1);
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(b"C:\\");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&7u32.to_le_bytes()); // dir 7: out of range
        b.extend_from_slice(&NONE.to_le_bytes());
        b.extend_from_slice(&[0u8; 8 * 3 + 4 + 1]);
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(b"x");
        std::fs::write(&p, &b).unwrap();
        let err = load_from(&p).err().unwrap();
        assert!(err.contains("points at folder"), "{err}");
    }
}
