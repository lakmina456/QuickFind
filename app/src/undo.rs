//! Undo for the last rename or move made in QuickFind (one step, kept while the program runs).

use parking_lot::Mutex;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rename,
    Move,
}

#[derive(Clone, Debug)]
pub struct Op {
    pub kind: Kind,
    /// (where it was, where it is now)
    pub pairs: Vec<(PathBuf, PathBuf)>,
}

static LAST: Mutex<Option<Op>> = parking_lot::const_mutex(None);

/// Remember an operation as the one to undo (an empty one clears nothing).
pub fn record(kind: Kind, pairs: Vec<(PathBuf, PathBuf)>) {
    if !pairs.is_empty() {
        *LAST.lock() = Some(Op { kind, pairs });
    }
}

pub fn take() -> Option<Op> {
    LAST.lock().take()
}

/// Menu text for the undo item, or None when there is nothing to undo.
pub fn label() -> Option<String> {
    LAST.lock().as_ref().map(|op| {
        let what = match op.kind {
            Kind::Rename => "rename",
            Kind::Move => "move",
        };
        if op.pairs.len() == 1 {
            let name = op.pairs[0].0.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            format!("Undo {what} of \"{name}\"")
        } else {
            format!("Undo {what} of {} items", op.pairs.len())
        }
    })
}

/// Put everything back. Items whose old place is taken, or that are gone, are skipped and counted.
pub fn undo() -> String {
    let Some(op) = take() else { return "Nothing to undo".into() };
    let (mut ok, mut skipped) = (0, 0);
    for (old, now) in op.pairs.iter().rev() {
        let case_only = old.parent() == now.parent()
            && old.file_name().map(|n| n.to_string_lossy().to_lowercase()) == now.file_name().map(|n| n.to_string_lossy().to_lowercase());
        if !now.exists() || (old.exists() && !case_only) {
            skipped += 1;
            continue;
        }
        let back = std::fs::rename(now, old).or_else(|_| {
            if op.kind == Kind::Move {
                crate::actions::copy_all(now, old).and_then(|_| crate::actions::remove_all(now))
            } else {
                Err(std::io::Error::other("rename failed"))
            }
        });
        if back.is_ok() {
            ok += 1
        } else {
            skipped += 1
        }
    }
    if skipped == 0 {
        format!("Undone: {ok} item(s) back where they were")
    } else {
        format!("Undone: {ok} item(s) back, {skipped} could not be (moved or replaced since)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_then_undo() {
        let dir = std::env::temp_dir().join(format!("qf-undo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        std::fs::write(&a, "x").unwrap();
        crate::actions::rename(&a.to_string_lossy(), "b.txt").unwrap();
        assert!(dir.join("b.txt").exists());
        assert!(label().unwrap().contains("a.txt"));
        // Renaming onto an existing name is refused.
        std::fs::write(&a, "y").unwrap();
        assert!(crate::actions::rename(&a.to_string_lossy(), "b.txt").is_err());
        std::fs::remove_file(&a).unwrap();
        assert!(undo().starts_with("Undone: 1"));
        assert!(a.exists() && !dir.join("b.txt").exists());
        assert!(label().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_writes_folders_and_files() {
        let dir = std::env::temp_dir().join(format!("qf-zip-{}", std::process::id()));
        let sub = dir.join("folder").join("inner");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("one.txt"), "hello").unwrap();
        std::fs::write(dir.join("two.txt"), "world").unwrap();
        let out = dir.join("out.zip");
        let msg = crate::actions::zip(
            &[dir.join("folder").to_string_lossy().into_owned(), dir.join("two.txt").to_string_lossy().into_owned()],
            &out,
        );
        assert!(msg.starts_with("Zipped 2 item(s), 2 file(s)"), "{msg}");
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("folder/inner/one.txt") && text.contains("two.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
