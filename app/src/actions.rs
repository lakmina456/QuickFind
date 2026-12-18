//! File actions: open with, properties, recycle bin delete, rename.

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// "Open with..." chooser.
pub fn open_with(path: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let (verb, file) = (wide("openas"), wide(path));
        unsafe {
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// The system Properties window.
pub fn properties(path: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW};
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;
        let (verb, file) = (wide("properties"), wide(path));
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_INVOKEIDLIST as _;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOW as _;
        unsafe {
            ShellExecuteExW(&mut info);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Move files and folders to the Recycle Bin.
pub fn recycle(paths: &[String]) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{
            SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW,
        };
        let mut from: Vec<u16> = Vec::new();
        for p in paths {
            from.extend(p.encode_utf16());
            from.push(0);
        }
        from.push(0);
        let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        op.wFunc = FO_DELETE as _;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as _;
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 {
            return Err(format!("Delete failed (code {rc})"));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Err("Recycle Bin is only available on Windows".into())
    }
}

/// Rename a file or folder in place.
pub fn rename(path: &str, new_name: &str) -> Result<(), String> {
    let new_name = new_name.trim();
    if new_name.is_empty() || new_name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("That name is not allowed".into());
    }
    let p = std::path::Path::new(path);
    let Some(parent) = p.parent() else { return Err("Cannot rename a drive".into()) };
    let target = parent.join(new_name);
    // Windows' rename replaces an existing file; never do that. A change of case only is fine.
    let same = p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == new_name.to_lowercase());
    if target.exists() && !same {
        return Err(format!("\"{new_name}\" already exists there"));
    }
    std::fs::rename(p, &target).map_err(|e| format!("Rename failed: {e}"))?;
    crate::undo::record(crate::undo::Kind::Rename, vec![(p.to_path_buf(), target)]);
    Ok(())
}

/// Copy or move files and folders into `dest`; never overwrites (adds " - copy"). Returns a summary.
pub fn transfer(paths: &[String], dest: &std::path::Path, mv: bool) -> String {
    let (mut ok, mut failed) = (0, 0);
    let mut moved = Vec::new();
    for p in paths {
        let src = std::path::Path::new(p);
        let Some(name) = src.file_name() else { continue };
        let mut target = dest.join(name);
        let mut n = 0;
        while target.exists() {
            n += 1;
            let stem = format!("{} - copy{}", name.to_string_lossy(), if n > 1 { format!(" {n}") } else { String::new() });
            target = dest.join(stem);
        }
        let done = if mv {
            std::fs::rename(src, &target).or_else(|_| copy_all(src, &target).and_then(|_| remove_all(src)))
        } else {
            copy_all(src, &target)
        };
        if done.is_ok() {
            ok += 1;
            if mv {
                moved.push((src.to_path_buf(), target));
            }
        } else {
            failed += 1
        }
    }
    if mv {
        crate::undo::record(crate::undo::Kind::Move, moved);
    }
    let verb = if mv { "Moved" } else { "Copied" };
    if failed == 0 {
        format!("{verb} {ok} item(s)")
    } else {
        format!("{verb} {ok} item(s), {failed} failed")
    }
}

pub(crate) fn copy_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_all(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

pub(crate) fn remove_all(p: &std::path::Path) -> std::io::Result<()> {
    if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// Zip files and folders into `zip_path`, in-process (Deflate). Folders keep their own name as the
/// top folder in the archive. Written to a temporary file first, so a failed zip leaves nothing
/// half-written behind. Returns a summary.
pub fn zip(paths: &[String], zip_path: &std::path::Path) -> String {
    match zip_inner(paths, zip_path) {
        Ok(n) => format!("Zipped {} item(s), {n} file(s)", paths.len()),
        Err(e) => format!("Zip failed: {e}"),
    }
}

fn zip_inner(paths: &[String], zip_path: &std::path::Path) -> Result<usize, String> {
    use std::path::Path;
    use zip::write::SimpleFileOptions;
    let part = zip_path.with_extension("zip.part");
    let file = std::fs::File::create(&part).map_err(|e| format!("cannot create {}: {e}", part.display()))?;
    let mut w = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let base = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let skip = [zip_path.to_path_buf(), part.clone()];
    let mut files = 0usize;

    fn options(base: SimpleFileOptions, meta: &std::fs::Metadata) -> SimpleFileOptions {
        let mut o = base.large_file(meta.len() >= 0xFFFF_FFFF);
        if let Ok(t) = meta.modified() {
            use chrono::{Datelike, Timelike};
            let t: chrono::DateTime<chrono::Local> = t.into();
            if let Ok(d) = zip::DateTime::from_date_and_time(
                t.year().clamp(1980, 2107) as u16,
                t.month() as u8,
                t.day() as u8,
                t.hour() as u8,
                t.minute() as u8,
                t.second() as u8,
            ) {
                o = o.last_modified_time(d);
            }
        }
        o
    }

    let result = (|| -> Result<(), String> {
        let mut stack: Vec<(std::path::PathBuf, String)> = Vec::new();
        for p in paths {
            let p = Path::new(p);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| format!("{} has no name", p.display()))?;
            stack.push((p.to_path_buf(), name));
        }
        while let Some((path, name)) = stack.pop() {
            if skip.iter().any(|s| s == &path) {
                continue;
            }
            let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.is_dir() {
                w.add_directory(format!("{name}/"), options(base, &meta)).map_err(|e| e.to_string())?;
                let mut children: Vec<_> = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?.flatten().collect();
                children.sort_by_key(|c| std::cmp::Reverse(c.file_name()));
                for c in children {
                    stack.push((c.path(), format!("{name}/{}", c.file_name().to_string_lossy())));
                }
            } else if meta.is_file() {
                w.start_file(name.as_str(), options(base, &meta)).map_err(|e| e.to_string())?;
                let mut f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                std::io::copy(&mut f, &mut w).map_err(|e| format!("{}: {e}", path.display()))?;
                files += 1;
            }
            // Links and other special entries are left out.
        }
        w.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let _ = std::fs::remove_file(zip_path);
    std::fs::rename(&part, zip_path).map_err(|e| format!("cannot save {}: {e}", zip_path.display()))?;
    Ok(files)
}

/// New names for a batch rename: replace `find` with `with` (blank find keeps the name), then
/// optionally add " 1", " 2" ... before the extension.
pub fn batch_names(names: &[String], find: &str, with: &str, number: bool) -> Vec<String> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mut s = if find.is_empty() { n.clone() } else { n.replace(find, with) };
            if number {
                let (stem, ext) = match s.rfind('.') {
                    Some(p) if p > 0 => (s[..p].to_string(), s[p..].to_string()),
                    _ => (s.clone(), String::new()),
                };
                s = format!("{stem} {}{ext}", i + 1);
            }
            s
        })
        .collect()
}

/// Rename every path to the matching new name (same folder). Returns a summary.
pub fn batch_rename(paths: &[String], new_names: &[String]) -> String {
    let (mut ok, mut failed) = (0, 0);
    let mut done = Vec::new();
    for (p, n) in paths.iter().zip(new_names) {
        if rename(p, n).is_ok() {
            ok += 1;
            if let Some(op) = crate::undo::take() {
                done.extend(op.pairs);
            }
        } else {
            failed += 1
        }
    }
    crate::undo::record(crate::undo::Kind::Rename, done);
    if failed == 0 {
        format!("Renamed {ok} item(s)")
    } else {
        format!("Renamed {ok} item(s), {failed} failed")
    }
}

/// Drag files out of QuickFind into Explorer, Outlook, Teams or any app that takes dropped files.
/// The shell builds the data (CF_HDROP and its own formats) and the drag image, exactly as when
/// dragging from Explorer. Blocks until the drop ends, as Windows drags do.
#[cfg(windows)]
pub fn drag_out(paths: &[String]) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        BHID_DataObject, ILFree, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName,
    };
    unsafe {
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
        for p in paths.iter().take(2_000) {
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut pidl, 0, None).is_ok() && !pidl.is_null() {
                pidls.push(pidl);
            }
        }
        if pidls.is_empty() {
            return Err("Those files are no longer there".into());
        }
        let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const ITEMIDLIST).collect();
        let result = (|| -> windows::core::Result<()> {
            let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&list)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            let hwnd = HWND(windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() as _);
            SHDoDragDrop(hwnd, &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)?;
            Ok(())
        })();
        for p in pidls {
            ILFree(Some(p));
        }
        result.map_err(|e| e.message().to_string())
    }
}

/// Dragging out uses the Windows shell; other systems are not wired up yet.
#[cfg(not(windows))]
pub fn drag_out(_paths: &[String]) -> Result<(), String> {
    Err("Dragging files out works on Windows only for now; use Copy file(s) instead.".into())
}

/// Put the files on the clipboard the way Explorer does, so they can be pasted into
/// Explorer, e-mail or chat.
pub fn copy_files_to_clipboard(paths: &[String]) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        let mut wide: Vec<u16> = Vec::new();
        for p in paths {
            wide.extend(p.encode_utf16());
            wide.push(0);
        }
        wide.push(0);
        let header = 20usize; // DROPFILES: offset, point (8), nc flag, wide flag
        let total = header + wide.len() * 2;
        let h = GlobalAlloc(GMEM_MOVEABLE, total);
        if h.is_null() {
            return Err("Out of memory".into());
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            return Err("Clipboard unavailable".into());
        }
        std::ptr::write_bytes(p, 0, header);
        *(p as *mut u32) = header as u32;
        *(p.add(16) as *mut i32) = 1; // fWide
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, p.add(header), wide.len() * 2);
        GlobalUnlock(h);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("Clipboard is busy".into());
        }
        EmptyClipboard();
        let ok = !SetClipboardData(15, h).is_null(); // CF_HDROP
        CloseClipboard();
        if ok {
            Ok(())
        } else {
            Err("Could not copy".into())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Err("Only available on Windows".into())
    }
}
