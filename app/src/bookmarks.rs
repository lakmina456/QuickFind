//! Bookmarks: saved searches (search text + filter), kept between runs.
//!
//! Pinned searches are kept at the top of the list; the first nine open with Ctrl+1..Ctrl+9.
//! The list can be exported to and imported from a JSON file.

use eframe::egui;

#[derive(Clone)]
pub struct Bookmark {
    pub name: String,
    pub query: String,
    pub filter: usize,
    pub pinned: bool,
}

fn file() -> std::path::PathBuf {
    crate::index::cache_path().with_file_name("bookmarks.txt")
}

pub fn load() -> Vec<Bookmark> {
    let Ok(text) = std::fs::read_to_string(file()) else { return Vec::new() };
    text.lines()
        .filter_map(|l| {
            let mut parts = l.splitn(4, '\t');
            let filter = parts.next()?.parse().ok()?;
            let name = parts.next()?.to_string();
            let query = parts.next().unwrap_or("").to_string();
            let pinned = parts.next() == Some("pinned");
            Some(Bookmark { name, query, filter, pinned })
        })
        .collect()
}

pub fn save(list: &[Bookmark]) {
    let text: String = list
        .iter()
        .map(|b| {
            let pin = if b.pinned { "\tpinned" } else { "" };
            format!("{}\t{}\t{}{pin}\n", b.filter, b.name.replace('\t', " "), b.query.replace(['\t', '\n'], " "))
        })
        .collect();
    if let Some(p) = file().parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(file(), text);
}

/// Draw the Bookmarks menu. Returns a bookmark to open, and a message for the status line.
pub fn menu(
    ui: &mut egui::Ui,
    list: &mut Vec<Bookmark>,
    query: &str,
    filter: usize,
    filter_name: &str,
) -> (Option<Bookmark>, Option<String>) {
    let mut open = None;
    let mut note = None;
    ui.menu_button("Bookmarks", |ui| {
        crate::widgets::menu_rows(ui);
        let can_add = !query.trim().is_empty() || filter != 0;
        if ui.add_enabled(can_add, egui::Button::new("Add to Bookmarks").shortcut_text("Ctrl+D")).clicked() {
            add(list, query, filter, filter_name);
            ui.close_menu();
        }
        let current = list.iter().position(|b| b.query == query && b.filter == filter);
        if ui.add_enabled(current.is_some(), egui::Button::new("Remove This Bookmark")).clicked() {
            if let Some(i) = current {
                list.remove(i);
                save(list);
            }
            ui.close_menu();
        }
        let pin_label = if current.is_some_and(|i| list[i].pinned) { "Unpin This Bookmark" } else { "Pin This Bookmark" };
        if ui.add_enabled(current.is_some(), egui::Button::new(pin_label)).clicked() {
            if let Some(i) = current {
                toggle_pin(list, i);
            }
            ui.close_menu();
        }
        ui.separator();
        if ui.add_enabled(!list.is_empty(), egui::Button::new("Export\u{2026}")).clicked() {
            ui.close_menu();
            if let Some(path) =
                rfd::FileDialog::new().set_file_name("QuickFind searches.json").add_filter("Saved searches", &["json"]).save_file()
            {
                note = Some(match std::fs::write(&path, export_json(list)) {
                    Ok(()) => format!("Exported {} saved searches", list.len()),
                    Err(e) => format!("Could not export saved searches: {e}"),
                });
            }
        }
        if ui.button("Import\u{2026}").clicked() {
            ui.close_menu();
            if let Some(path) = rfd::FileDialog::new().add_filter("Saved searches", &["json"]).pick_file() {
                note = Some(match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| import_json(list, &t)) {
                    Ok(n) => format!("Imported {n} saved searches"),
                    Err(e) => format!("Could not import saved searches: {e}"),
                });
            }
        }
        if !list.is_empty() {
            ui.separator();
        }
        for (i, b) in list.iter().enumerate() {
            let mut btn = egui::Button::new(if b.pinned { format!("\u{1F4CC} {}", b.name) } else { b.name.clone() });
            if i < 9 {
                btn = btn.shortcut_text(format!("Ctrl+{}", i + 1));
            }
            if ui.add(btn).clicked() {
                open = Some(b.clone());
                ui.close_menu();
            }
        }
    });
    (open, note)
}

/// Pin or unpin a saved search, keeping pinned ones together at the top (newly pinned last among them).
pub fn toggle_pin(list: &mut Vec<Bookmark>, i: usize) {
    if i >= list.len() {
        return;
    }
    let mut b = list.remove(i);
    b.pinned = !b.pinned;
    let pinned_count = list.iter().filter(|x| x.pinned).count();
    list.insert(pinned_count.min(list.len()), b);
    save(list);
}

/// Move a saved search one place up or down within its group (pinned or not).
pub fn nudge(list: &mut [Bookmark], i: usize, up: bool) {
    let j = if up { i.checked_sub(1) } else { Some(i + 1) };
    if let Some(j) = j {
        if j < list.len() && list[j].pinned == list[i].pinned {
            list.swap(i, j);
            save(list);
        }
    }
}

pub fn remove(list: &mut Vec<Bookmark>, i: usize) {
    if i < list.len() {
        list.remove(i);
        save(list);
    }
}

/// JSON with filters by name, so a file still means the same after filters are added or reordered.
pub fn export_json(list: &[Bookmark]) -> String {
    let items: Vec<serde_json::Value> = list
        .iter()
        .map(|b| {
            serde_json::json!({
                "name": b.name,
                "query": b.query,
                "filter": crate::filters::FILTERS.get(b.filter).map(|f| f.0).unwrap_or(""),
                "pinned": b.pinned,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({ "quickfind_saved_searches": 1, "searches": items })).unwrap_or_default()
}

/// Add the searches in an exported file, skipping ones already saved, and save. Returns how many were added.
pub fn import_json(list: &mut Vec<Bookmark>, text: &str) -> Result<usize, String> {
    let n = merge_json(list, text)?;
    save(list);
    Ok(n)
}

/// The import itself, without saving.
fn merge_json(list: &mut Vec<Bookmark>, text: &str) -> Result<usize, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not a saved-searches file ({e})"))?;
    let items = v.get("searches").and_then(|s| s.as_array()).ok_or("the file has no \"searches\" list")?;
    let mut added = 0;
    for it in items.iter().take(500) {
        let query: String = it.get("query").and_then(|q| q.as_str()).unwrap_or("").chars().take(300).collect();
        let fname = it.get("filter").and_then(|f| f.as_str()).unwrap_or("");
        let filter = crate::filters::FILTERS.iter().position(|f| f.0.eq_ignore_ascii_case(fname)).unwrap_or(0);
        if (query.trim().is_empty() && filter == 0) || list.iter().any(|b| b.query == query && b.filter == filter) {
            continue;
        }
        let name: String = it
            .get("name")
            .and_then(|n| n.as_str())
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(query.trim())
            .chars()
            .take(80)
            .collect();
        let pinned = it.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false);
        let b = Bookmark { name, query, filter, pinned };
        if pinned {
            let at = list.iter().filter(|x| x.pinned).count();
            list.insert(at, b);
        } else {
            list.push(b);
        }
        added += 1;
    }
    Ok(added)
}

pub fn add(list: &mut Vec<Bookmark>, query: &str, filter: usize, filter_name: &str) {
    if query.trim().is_empty() && filter == 0 {
        return;
    }
    if list.iter().any(|b| b.query == query && b.filter == filter) {
        return;
    }
    let name = match (query.trim().is_empty(), filter) {
        (true, _) => filter_name.to_string(),
        (false, 0) => query.trim().to_string(),
        (false, _) => format!("{} ({filter_name})", query.trim()),
    };
    list.push(Bookmark { name, query: query.to_string(), filter, pinned: false });
    save(list);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(name: &str, pinned: bool) -> Bookmark {
        Bookmark { name: name.into(), query: name.into(), filter: 0, pinned }
    }

    #[test]
    fn export_then_import_round_trips() {
        let list = vec![b("pinned one", true), Bookmark { name: "docs".into(), query: "report".into(), filter: 4, pinned: false }];
        let json = export_json(&list);
        let mut fresh = Vec::new();
        assert_eq!(merge_json(&mut fresh, &json).unwrap(), 2);
        assert_eq!(fresh[0].name, "pinned one");
        assert!(fresh[0].pinned);
        assert_eq!(fresh[1].filter, 4);
        // A second import adds nothing.
        assert_eq!(merge_json(&mut fresh, &json).unwrap(), 0);
        assert!(merge_json(&mut fresh, "not json").is_err());
    }
}
