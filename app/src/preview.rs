//! What the preview pane shows for one selected file or folder.

use crate::dates::format_filetime;
use crate::filters::{kind_of, Kind};
use crate::index::Index;
use crate::platform::{attrib_text, human_size};
use eframe::egui;
use parking_lot::Mutex;
use std::io::Read;
use std::sync::Arc;

pub enum Body {
    Image(String),
    /// First page of a PDF, rendered on a worker thread.
    Pdf(Arc<Mutex<PdfState>>),
    Text(String),
    Note(String),
    /// Office and other documents, drawn by the Windows preview handler for the extension.
    Shell(String),
}

pub enum PdfState {
    Loading,
    /// `uri` names the PNG bytes for egui's image loader.
    Ready {
        uri: String,
        png: Arc<[u8]>,
        pages: u32,
    },
    Failed,
}

pub struct Preview {
    pub path: String,
    pub name: String,
    pub kind_label: String,
    pub rows: Vec<(&'static str, String)>,
    pub body: Body,
}

const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "bmp", "webp"];
const MAX_IMAGE: u64 = 30 * 1024 * 1024;
/// Pixel width the first PDF page is rendered at (sharp on high-DPI screens).
#[cfg(windows)]
const PDF_RENDER_WIDTH: u32 = 640;

pub fn build(idx: &Index, id: u32, ctx: &egui::Context) -> Option<Preview> {
    let e = idx.entries.get(id as usize)?;
    let path = idx.full_path(e);
    let ext = idx.extension(e).to_lowercase();
    let is_dir = e.is_dir();
    let kind_label = if is_dir {
        "Folder".to_string()
    } else if ext.is_empty() {
        "File".to_string()
    } else {
        format!("{} file", ext.to_uppercase())
    };
    let mut rows = Vec::new();
    rows.push((
        "Type",
        if is_dir {
            "Folder".to_string()
        } else if ext.is_empty() {
            "File".to_string()
        } else {
            format!("{} file", ext.to_uppercase())
        },
    ));
    if is_dir {
        rows.push(("Contains", format!("{} items", e.children)));
        if e.size != crate::index::NO_SIZE {
            rows.push(("Total size", human_size(e.size)));
        }
    } else {
        rows.push(("Size", format!("{}  ({} bytes)", human_size(e.size), crate::platform::thousands(e.size))));
    }
    rows.push(("Modified", format_filetime(e.mtime())));
    rows.push(("Created", format_filetime(e.ctime())));
    rows.push(("Location", idx.dir_path(e).to_string()));
    if !is_dir && crate::props::has_props(&ext) {
        if let Some(p) = crate::props::cached(&path, e.mtime()) {
            rows.extend(p.rows());
        }
    }
    let attrs = attrib_text(e.attrs);
    if !attrs.is_empty() {
        rows.push(("Attributes", attrs));
    }
    let body = if is_dir {
        Body::Note("Folder".into())
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        if e.size <= MAX_IMAGE {
            Body::Image(format!("file://{path}"))
        } else {
            Body::Note("Picture is too large to preview".into())
        }
    } else if crate::shell_preview::supported(&ext) {
        Body::Shell(ext.clone())
    } else if ext == "pdf" && cfg!(windows) {
        Body::Pdf(spawn_pdf(path.clone(), ctx.clone()))
    } else if matches!(kind_of(&ext), Kind::Audio | Kind::Video | Kind::Archive | Kind::Exe) {
        Body::Note("No preview for this kind of file".into())
    } else {
        match sniff_text(&path) {
            Some(t) => Body::Text(t),
            None => Body::Note("No preview for this kind of file".into()),
        }
    };
    Some(Preview { name: idx.name(e).to_string(), path, kind_label, rows, body })
}

/// Render the PDF's first page in the background and repaint when done.
fn spawn_pdf(path: String, ctx: egui::Context) -> Arc<Mutex<PdfState>> {
    let state = Arc::new(Mutex::new(PdfState::Loading));
    let slot = Arc::downgrade(&state);
    std::thread::spawn(move || {
        // Skip the work if the selection already moved on.
        if slot.strong_count() == 0 {
            return;
        }
        let result = render_pdf(&path);
        if let Some(slot) = slot.upgrade() {
            *slot.lock() = match result {
                Some((png, pages)) => PdfState::Ready { uri: format!("bytes://pdf-preview/{path}.png"), png: png.into(), pages },
                None => PdfState::Failed,
            };
            ctx.request_repaint();
        }
    });
    state
}

/// PNG bytes of page one and the page count, via Windows.Data.Pdf.
#[cfg(windows)]
fn render_pdf(path: &str) -> Option<(Vec<u8>, u32)> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    fn inner(path: &str) -> windows::core::Result<(Vec<u8>, u32)> {
        use windows::core::HSTRING;
        use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
        use windows::Storage::StorageFile;
        use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.get()?;
        let doc = PdfDocument::LoadFromFileAsync(&file)?.get()?;
        let pages = doc.PageCount()?;
        let page = doc.GetPage(0)?;
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(PDF_RENDER_WIDTH)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.get()?;
        let size = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.get()?;
        let mut png = vec![0u8; size as usize];
        reader.ReadBytes(&mut png)?;
        Ok((png, pages))
    }
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    // `inner` drops every WinRT object before COM is released.
    let out = inner(path).ok().filter(|(png, _)| !png.is_empty());
    if com {
        unsafe { CoUninitialize() };
    }
    out
}

#[cfg(not(windows))]
fn render_pdf(_path: &str) -> Option<(Vec<u8>, u32)> {
    None
}

/// The start of a text file, or None when it looks binary.
fn sniff_text(path: &str) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 6000];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.contains(&0) {
        return None;
    }
    let s = String::from_utf8_lossy(&buf).into_owned();
    let total = s.chars().count();
    let bad = s.chars().filter(|c| *c == '\u{FFFD}').count();
    if total > 0 && bad * 20 > total {
        return None;
    }
    let mut out: String = s.lines().take(60).collect::<Vec<_>>().join("\n");
    if out.chars().count() > 2500 {
        out = out.chars().take(2500).collect();
    }
    Some(out)
}
