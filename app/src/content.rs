//! Content index: the words inside files in the folders the user picks, read in the background so
//! `content:` answers at once for those files. Text files are read as UTF-8 or UTF-16; Word, Excel,
//! PowerPoint and OpenDocument files are unpacked; on Windows, other documents (such as PDF) go
//! through the installed IFilters, the same text extractors Windows Search uses. Files outside the
//! chosen folders are still searched the slow way, by opening them.

use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// Files larger than this are not read.
const MAX_FILE: u64 = 50 * 1024 * 1024;
/// At most this many different words are kept from one file.
const MAX_WORDS: usize = 50_000;
const FILE_VERSION: &str = "QFCONTENT 1";

#[derive(Default)]
pub struct ContentIndex {
    /// Lower-case path to document number.
    docs: HashMap<String, u32>,
    /// Document number to (path, modification time); a removed document keeps its slot, empty.
    files: Vec<(String, u64)>,
    /// Word to the sorted document numbers that contain it.
    words: HashMap<String, Vec<u32>>,
    /// Lower-case folders this index covers.
    roots: Vec<String>,
}

static INDEX: RwLock<Option<ContentIndex>> = RwLock::new(None);
static FOLDERS: RwLock<Vec<String>> = RwLock::new(Vec::new());
/// Raised to ask the background reader to start over (folders changed).
static GENERATION: AtomicU64 = AtomicU64::new(0);
pub static RUNNING: AtomicBool = AtomicBool::new(false);
pub static FILES: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

fn store_path() -> PathBuf {
    crate::platform::data_dir().join("content.idx")
}

/// Split text into lower-case words of 2 to 40 letters or digits.
pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| (2..=40).contains(&w.chars().count())).map(|w| w.to_lowercase())
}

impl ContentIndex {
    fn covers(&self, lower_path: &str) -> bool {
        self.roots.iter().any(|r| lower_path.starts_with(r.as_str()) && lower_path[r.len()..].starts_with(['\\', '/']))
    }

    fn add(&mut self, path: &str, mtime: u64, text: &str) {
        let lower = path.to_lowercase();
        let id = match self.docs.get(&lower) {
            Some(&id) => {
                self.remove_words(id);
                self.files[id as usize] = (path.to_string(), mtime);
                id
            }
            None => {
                let id = self.files.len() as u32;
                self.files.push((path.to_string(), mtime));
                self.docs.insert(lower, id);
                id
            }
        };
        let mut seen = HashSet::new();
        for w in words(text) {
            if seen.len() >= MAX_WORDS {
                break;
            }
            if seen.insert(w.clone()) {
                let list = self.words.entry(w).or_default();
                if let Err(at) = list.binary_search(&id) {
                    list.insert(at, id);
                }
            }
        }
    }

    fn remove_words(&mut self, id: u32) {
        self.words.retain(|_, list| {
            if let Ok(at) = list.binary_search(&id) {
                list.remove(at);
            }
            !list.is_empty()
        });
    }

    fn remove(&mut self, lower: &str) {
        if let Some(id) = self.docs.remove(lower) {
            self.remove_words(id);
            self.files[id as usize] = (String::new(), 0);
        }
    }

    /// Some(found) when this file is in the index and unchanged since it was read; None when the
    /// caller has to open the file itself.
    fn lookup(&self, lower_path: &str, mtime: u64, needle: &str) -> Option<bool> {
        if !self.covers(lower_path) {
            return None;
        }
        let &id = self.docs.get(lower_path)?;
        if self.files[id as usize].1 != mtime {
            return None;
        }
        let terms: Vec<String> = words(needle).collect();
        if terms.is_empty() {
            return None;
        }
        // Every word typed must be a whole word of the file (in any order).
        Some(terms.iter().all(|t| self.words.get(t).is_some_and(|l| l.binary_search(&id).is_ok())))
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        writeln!(f, "{FILE_VERSION}")?;
        for r in &self.roots {
            writeln!(f, "R\t{r}")?;
        }
        for (p, m) in &self.files {
            writeln!(f, "D\t{m}\t{p}")?;
        }
        for (w, list) in &self.words {
            let ids: Vec<String> = list.iter().map(u32::to_string).collect();
            writeln!(f, "W\t{w}\t{}", ids.join(","))?;
        }
        f.flush()?;
        drop(f);
        std::fs::rename(tmp, path)
    }

    fn load(path: &Path) -> Option<ContentIndex> {
        let f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
        let mut lines = f.lines();
        if lines.next()?.ok()? != FILE_VERSION {
            return None;
        }
        let mut ix = ContentIndex::default();
        for line in lines {
            let line = line.ok()?;
            let mut parts = line.splitn(3, '\t');
            match (parts.next(), parts.next(), parts.next()) {
                (Some("R"), Some(r), None) => ix.roots.push(r.to_string()),
                (Some("D"), Some(m), Some(p)) => {
                    let id = ix.files.len() as u32;
                    if !p.is_empty() {
                        ix.docs.insert(p.to_lowercase(), id);
                    }
                    ix.files.push((p.to_string(), m.parse().ok()?));
                }
                (Some("W"), Some(w), Some(ids)) => {
                    let list: Vec<u32> = ids.split(',').filter_map(|i| i.parse().ok()).filter(|&i| (i as usize) < ix.files.len()).collect();
                    ix.words.insert(w.to_string(), list);
                }
                _ => return None,
            }
        }
        Some(ix)
    }
}

/// Answer `content:` from the index when it can: Some(found), or None to open the file.
/// `filetime` is the entry's modification time; only whole seconds are compared.
pub fn lookup(path: &str, filetime: u64, needle: &str) -> Option<bool> {
    INDEX.read().as_ref()?.lookup(&path.to_lowercase(), filetime / 10_000_000, needle)
}

/// Index these folders from now on (empty: none). Starts the background reader the first time.
pub fn set_folders(folders: &[String]) {
    let clean: Vec<String> = if crate::policy::content_search_off() {
        Vec::new()
    } else {
        folders.iter().map(|f| f.trim().trim_end_matches(['\\', '/']).to_string()).filter(|f| !f.is_empty()).collect()
    };
    if *FOLDERS.read() == clean && STARTED.load(Ordering::Relaxed) {
        return;
    }
    *FOLDERS.write() = clean;
    GENERATION.fetch_add(1, Ordering::Relaxed);
    if !STARTED.swap(true, Ordering::Relaxed) {
        std::thread::Builder::new().name("content-index".into()).spawn(|| crate::applog::guard("content index", run)).ok();
    }
}

fn run() {
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    if let Some(ix) = ContentIndex::load(&store_path()) {
        FILES.store(ix.docs.len(), Ordering::Relaxed);
        *INDEX.write() = Some(ix);
    }
    loop {
        let gen = GENERATION.load(Ordering::Relaxed);
        let folders = FOLDERS.read().clone();
        if !folders.is_empty() {
            RUNNING.store(true, Ordering::Relaxed);
            if pass(&folders, gen) {
                if let Some(ix) = INDEX.read().as_ref() {
                    if let Err(e) = ix.save(&store_path()) {
                        crate::applog::warn(format!("content index not saved: {e}"));
                    }
                }
            }
            RUNNING.store(false, Ordering::Relaxed);
        } else if INDEX.read().is_some() {
            *INDEX.write() = None;
            FILES.store(0, Ordering::Relaxed);
            let _ = std::fs::remove_file(store_path());
        }
        // Look again every 30 minutes, or straight away when the folders change.
        for _ in 0..(30 * 60) {
            if GENERATION.load(Ordering::Relaxed) != gen {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

/// One pass over the folders: read new and changed files, drop removed ones. False if stopped early.
fn pass(folders: &[String], gen: u64) -> bool {
    let roots: Vec<String> = folders.iter().map(|f| f.to_lowercase()).collect();
    {
        let mut g = INDEX.write();
        let ix = g.get_or_insert_with(ContentIndex::default);
        if ix.roots != roots {
            *ix = ContentIndex { roots: roots.clone(), ..ContentIndex::default() };
        }
    }
    let mut seen = HashSet::new();
    let mut stack: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
    let mut since_save = 0;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            if GENERATION.load(Ordering::Relaxed) != gen {
                return false;
            }
            let Ok(md) = ent.metadata() else { continue };
            let path = ent.path();
            if md.is_dir() {
                if !md.file_type().is_symlink() {
                    stack.push(path);
                }
                continue;
            }
            let p = path.to_string_lossy().into_owned();
            let lower = p.to_lowercase();
            let mtime = crate::scan::meta_times(&md).1 / 10_000_000;
            seen.insert(lower.clone());
            let fresh = INDEX.read().as_ref().is_some_and(|ix| ix.docs.get(&lower).is_some_and(|&id| ix.files[id as usize].1 == mtime));
            if fresh || md.len() == 0 || md.len() > MAX_FILE {
                continue;
            }
            let text = extract(&path).unwrap_or_default();
            if let Some(ix) = INDEX.write().as_mut() {
                ix.add(&p, mtime, &text);
                FILES.store(ix.docs.len(), Ordering::Relaxed);
            }
            since_save += 1;
            if since_save >= 2000 {
                since_save = 0;
                if let Some(ix) = INDEX.read().as_ref() {
                    let _ = ix.save(&store_path());
                }
            }
            // Leave the disk to the user now and then.
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if let Some(ix) = INDEX.write().as_mut() {
        let gone: Vec<String> = ix.docs.keys().filter(|k| !seen.contains(*k)).cloned().collect();
        for k in gone {
            ix.remove(&k);
        }
        FILES.store(ix.docs.len(), Ordering::Relaxed);
    }
    true
}

const TEXT_EXTS: &[&str] = &[
    "txt", "md", "csv", "tsv", "log", "json", "xml", "html", "htm", "css", "js", "ts", "py", "rs", "c", "h", "cpp", "cs", "java", "go",
    "rb", "php", "sql", "ini", "cfg", "conf", "yaml", "yml", "toml", "bat", "ps1", "sh", "tex", "srt",
];
const ZIP_DOCS: &[(&str, &str)] =
    &[("docx", "word/"), ("xlsx", "xl/"), ("pptx", "ppt/slides/"), ("odt", "content.xml"), ("ods", "content.xml"), ("odp", "content.xml")];
#[cfg(windows)]
const FILTER_EXTS: &[&str] = &["pdf", "doc", "xls", "ppt", "rtf", "msg", "eml", "vsdx"];

/// The text of one file, or None when it holds none that can be read.
pub fn extract(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if TEXT_EXTS.contains(&ext.as_str()) {
        let mut buf = Vec::new();
        std::fs::File::open(path).ok()?.take(MAX_FILE).read_to_end(&mut buf).ok()?;
        return Some(decode_text(&buf));
    }
    if let Some(&(_, prefix)) = ZIP_DOCS.iter().find(|(e, _)| *e == ext) {
        return zip_text(path, prefix);
    }
    #[cfg(windows)]
    if FILTER_EXTS.contains(&ext.as_str()) {
        return ifilter_text(path);
    }
    None
}

/// Text bytes as UTF-8, or UTF-16 when they start with its byte-order mark or look like it.
pub fn decode_text(buf: &[u8]) -> String {
    let utf16 = |b: &[u8], le: bool| {
        let units: Vec<u16> =
            b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match buf {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // ASCII written as UTF-16LE without a mark: every second byte is zero.
        b if b.len() >= 4 && b.iter().skip(1).step_by(2).take(64).all(|&x| x == 0) => utf16(b, true),
        b => String::from_utf8_lossy(b).into_owned(),
    }
}

/// The text inside the XML parts of an Office or OpenDocument file.
fn zip_text(path: &Path, prefix: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut out = String::new();
    for i in 0..z.len() {
        let Ok(mut f) = z.by_index(i) else { continue };
        let Ok(name) = f.name().map(|n| n.into_owned()) else { continue };
        if !(name.starts_with(prefix) || name == prefix) || !name.ends_with(".xml") || f.size() > MAX_FILE {
            continue;
        }
        let mut xml = String::new();
        if f.read_to_string(&mut xml).is_ok() {
            out.push_str(&strip_tags(&xml));
            out.push(' ');
        }
    }
    Some(out)
}

/// XML text with the tags taken out (each tag becomes a space, so words don't run together).
pub fn strip_tags(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 2);
    let mut in_tag = false;
    for c in xml.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
}

#[cfg(windows)]
fn ifilter_text(path: &Path) -> Option<String> {
    use windows::core::{IUnknown, Interface, HSTRING, PWSTR};
    use windows::Win32::Storage::IndexServer::{
        IFilter, LoadIFilter, CHUNK_TEXT, FILTER_E_END_OF_CHUNKS, FILTER_E_NO_MORE_TEXT, IFILTER_INIT_APPLY_INDEX_ATTRIBUTES,
        IFILTER_INIT_CANON_PARAGRAPHS, STAT_CHUNK,
    };
    unsafe {
        let mut raw = std::ptr::null_mut();
        LoadIFilter(&HSTRING::from(path.as_os_str()), None::<&IUnknown>, &mut raw).ok()?;
        let filter = IFilter::from_raw(raw);
        let mut flags = 0u32;
        let init = (IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_APPLY_INDEX_ATTRIBUTES.0) as u32;
        if filter.Init(init, &[], &mut flags) < 0 {
            return None;
        }
        let mut out = String::new();
        let mut buf = vec![0u16; 8192];
        loop {
            let mut chunk = STAT_CHUNK::default();
            let hr = filter.GetChunk(&mut chunk);
            if hr == FILTER_E_END_OF_CHUNKS.0 || (hr < 0 && !out.is_empty()) {
                break;
            }
            if hr < 0 {
                return None;
            }
            if chunk.flags != CHUNK_TEXT {
                continue;
            }
            loop {
                let mut n = buf.len() as u32;
                let hr = filter.GetText(&mut n, PWSTR(buf.as_mut_ptr()));
                if hr == FILTER_E_NO_MORE_TEXT.0 || hr < 0 {
                    break;
                }
                out.push_str(&String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]));
                out.push(' ');
                if out.len() as u64 > MAX_FILE {
                    return Some(out);
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_text_is_read() {
        let mut b = vec![0xFF, 0xFE];
        b.extend("Acme contract".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode_text(&b), "Acme contract");
        let bare: Vec<u8> = "Acme".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode_text(&bare), "Acme");
        assert_eq!(decode_text("plain é".as_bytes()), "plain é");
    }

    #[test]
    fn tags_do_not_join_words() {
        assert_eq!(words(&strip_tags("<w:t>Acme</w:t><w:t>Ltd &amp; Co</w:t>")).collect::<Vec<_>>(), vec!["acme", "ltd", "co"]);
    }

    #[test]
    fn the_index_answers_only_for_files_it_has_read() {
        let mut ix = ContentIndex { roots: vec!["c:\\docs".into()], ..ContentIndex::default() };
        ix.add("C:\\Docs\\deal.txt", 7, "The Acme contract, signed in May");
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 7, "acme contract"), Some(true));
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 7, "signed acme"), Some(true));
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 7, "acme sig"), Some(false));
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 7, "globex"), Some(false));
        // Changed since it was read, outside the folders, or never read: open the file instead.
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 8, "acme"), None);
        assert_eq!(ix.lookup("c:\\other\\deal.txt", 7, "acme"), None);
        assert_eq!(ix.lookup("c:\\docs\\new.txt", 7, "acme"), None);
        ix.add("C:\\Docs\\deal.txt", 9, "Globex only");
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 9, "acme"), Some(false));
        ix.remove("c:\\docs\\deal.txt");
        assert_eq!(ix.lookup("c:\\docs\\deal.txt", 9, "globex"), None);
    }

    #[test]
    fn word_files_are_unpacked() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("qf-docx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("deal.docx");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("word/document.xml", opt).unwrap();
        z.write_all(b"<w:document><w:t>Acme</w:t><w:t>renewal</w:t></w:document>").unwrap();
        z.start_file("docProps/core.xml", opt).unwrap();
        z.write_all(b"<cp:keywords>hidden</cp:keywords>").unwrap();
        z.finish().unwrap();
        let text = extract(&path).unwrap();
        assert_eq!(words(&text).collect::<Vec<_>>(), vec!["acme", "renewal"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_index_survives_a_save() {
        let dir = std::env::temp_dir().join(format!("qf-content-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ix = ContentIndex { roots: vec!["/srv/docs".into()], ..ContentIndex::default() };
        ix.add("/srv/docs/a.md", 3, "quarterly revenue");
        ix.save(&dir.join("c.idx")).unwrap();
        let back = ContentIndex::load(&dir.join("c.idx")).unwrap();
        assert_eq!(back.lookup("/srv/docs/a.md", 3, "revenue"), Some(true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
