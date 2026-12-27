//! The results grid: header, rows, icons, match highlighting and the row context menu.

use crate::dates::format_filetime;
use crate::filters::{kind_of, Kind};
use crate::index::{Entry, Index};
use crate::platform::{attrib_text, size_text};
use crate::search::SortKey;
use crate::theme::{self, Pal};
use eframe::egui::{self, text::LayoutJob, Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Shape, Stroke, TextFormat, Vec2};
use egui_extras::{Column, TableBuilder};

#[derive(Clone, Copy)]
pub struct Columns {
    pub path: bool,
    pub size: bool,
    pub extension: bool,
    pub modified: bool,
    pub created: bool,
    pub attributes: bool,
}

impl Default for Columns {
    fn default() -> Self {
        Columns { path: true, size: true, extension: false, modified: true, created: false, attributes: false }
    }
}

pub enum RowAction {
    Click {
        row: usize,
        id: u32,
        ctrl: bool,
        shift: bool,
    },
    Open(u32),
    OpenWith(u32),
    OpenPath(u32),
    CopyFull(u32),
    CopyName(u32),
    CopyPath(u32),
    Rename(u32),
    Delete(u32),
    Zip(u32),
    CopyFiles(u32),
    /// The row was dragged: start a drag of it (or of the selection it belongs to) to other apps.
    DragOut(u32),
    BatchRename(u32),
    CopyTo(u32),
    MoveTo(u32),
    Properties(u32),
    /// A custom action from Options, by its place in the list.
    Custom(u32, usize),
    Sort(SortKey),
    /// Double-click on the Name or Location header: fit the columns to the results again.
    FitColumns,
}

pub struct TableView<'a> {
    pub index: &'a Index,
    pub ids: &'a [u32],
    pub selected: &'a std::collections::HashSet<u32>,
    pub sort: SortKey,
    pub ascending: bool,
    pub columns: Columns,
    pub scroll_to: Option<usize>,
    pub pal: Pal,
    pub row_h: f32,
    /// Lower-case text pieces of the search, highlighted inside names.
    pub terms: &'a [String],
    pub icons: &'a std::cell::RefCell<crate::icons::IconCache>,
    /// Bumped to forget dragged column widths and fit Name to the results again.
    pub layout_gen: u64,
}

/// Width of a date and time column.
const DATE_W: f32 = 168.0;
/// Space before the first column, in line with the search box.
const INDENT: f32 = 15.0;
/// How far the selection band stays from the table's edges.
const ROW_INSET: f32 = 6.0;

struct Col {
    key: SortKey,
    title: &'static str,
    width: f32,
    min: f32,
    right: bool,
}

impl<'a> TableView<'a> {
    pub fn show(&self, ui: &mut egui::Ui, actions: &mut Vec<RowAction>) {
        let mut c = self.columns;
        let room = ui.available_width();
        let widths = |c: &Columns| {
            [(c.size, 96.0), (c.extension, 64.0), (c.modified, DATE_W), (c.created, DATE_W), (c.attributes, 64.0)]
                .iter()
                .map(|&(on, w)| if on { w } else { 0.0 })
                .sum::<f32>()
        };
        // Names come first: a narrow table leaves columns out, from the right, rather than
        // cutting them in half. The inspector still shows the values.
        const NAME_MIN: f32 = 200.0;
        if room - widths(&c) < NAME_MIN {
            c.attributes = false;
        }
        if room - widths(&c) < NAME_MIN {
            c.created = false;
        }
        if room - widths(&c) < NAME_MIN {
            c.modified = false;
        }
        let flex = (room - widths(&c)).max(NAME_MIN);
        c.path &= flex >= 300.0;
        // A steady split, so columns do not jump while typing; "fit columns" measures the names.
        let name_w = if !c.path {
            flex
        } else if self.layout_gen == 0 {
            (flex * 0.55).min(520.0)
        } else {
            self.fit_name_width(ui).clamp(flex * 0.25, flex * 0.7)
        };
        let loc_w = flex - name_w;
        let mut cols = vec![Col { key: SortKey::Name, title: "Name", width: name_w, min: 120.0, right: false }];
        if c.path {
            cols.push(Col { key: SortKey::Path, title: "Location", width: loc_w, min: 100.0, right: false });
        }
        if c.size {
            cols.push(Col { key: SortKey::Size, title: "Size", width: 96.0, min: 84.0, right: true });
        }
        if c.extension {
            cols.push(Col { key: SortKey::Extension, title: "Ext", width: 64.0, min: 56.0, right: false });
        }
        if c.modified {
            cols.push(Col { key: SortKey::Modified, title: "Modified", width: DATE_W, min: 140.0, right: false });
        }
        if c.created {
            cols.push(Col { key: SortKey::Created, title: "Created", width: DATE_W, min: 140.0, right: false });
        }
        if c.attributes {
            cols.push(Col { key: SortKey::Attributes, title: "Attr", width: 64.0, min: 56.0, right: false });
        }
        let n_cols = cols.len();
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let table_x = ui.max_rect().x_range();
        let room_id = egui::Id::new("results-room");
        let refit = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(room_id, room), room) != room);
        // No column rules at rest; one shows while the pointer is on a column edge to drag it.
        ui.visuals_mut().widgets.noninteractive.bg_stroke = Stroke::NONE;
        // paint_row_bg draws the hover band.
        ui.visuals_mut().widgets.hovered.bg_fill = Color32::TRANSPARENT;
        let mut table = TableBuilder::new(ui)
            .striped(false)
            .resizable(true)
            .sense(Sense::click_and_drag())
            .cell_layout(Layout::left_to_right(Align::Center))
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .id_salt(("results", self.layout_gen));
        for (i, col) in cols.iter().enumerate() {
            let spec = if i + 1 == n_cols { Column::remainder().at_least(col.min) } else { Column::initial(col.width).at_least(col.min) };
            table = table.column(spec.clip(true));
        }
        // Fit the columns again when the room for them changes (window size, inspector).
        if refit {
            table.reset();
        }
        if let Some(r) = self.scroll_to {
            table = table.scroll_to_row(r, None);
        }
        let pal = self.pal;
        table
            .header(32.0, |mut header| {
                for (i, col) in cols.iter().enumerate() {
                    header.col(|ui| {
                        let rect = ui.max_rect();
                        let resp = ui.interact(rect, ui.id().with(col.title), Sense::click());
                        let sorted_name = match (col.key == self.sort, self.ascending) {
                            (true, true) => format!("{}, sorted ascending", col.title),
                            (true, false) => format!("{}, sorted descending", col.title),
                            _ => format!("Sort by {}", col.title),
                        };
                        crate::widgets::accessible(ui, &resp, rect.shrink(2.0), 4.0, egui::WidgetType::Button, &sorted_name, None);
                        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, pal.line2));
                        let sorted = col.key == self.sort;
                        let color = if resp.hovered() || sorted { pal.text } else { pal.dim };
                        let layout = if col.right { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
                        ui.with_layout(layout, |ui| {
                            ui.add_space(if col.right {
                                16.0
                            } else if i == 0 {
                                INDENT
                            } else {
                                12.0
                            });
                            let font = if sorted { theme::semibold(12.0) } else { theme::regular(12.0) };
                            ui.label(RichText::new(col.title).font(font).color(color));
                            if sorted {
                                ui.add_space(6.0);
                                let (r, _) = ui.allocate_exact_size(Vec2::new(7.0, 4.0), Sense::hover());
                                let pts = if self.ascending {
                                    vec![r.left_bottom(), r.right_bottom(), egui::pos2(r.center().x, r.top())]
                                } else {
                                    vec![r.left_top(), r.right_top(), egui::pos2(r.center().x, r.bottom())]
                                };
                                ui.painter().add(Shape::convex_polygon(pts, pal.dim, Stroke::NONE));
                            }
                        });
                        if resp.double_clicked() && matches!(col.key, SortKey::Name | SortKey::Path) {
                            actions.push(RowAction::FitColumns);
                        } else if resp.clicked() {
                            actions.push(RowAction::Sort(col.key));
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(self.row_h, self.ids.len(), |mut row| {
                    let r = row.index();
                    let id = self.ids[r];
                    let Some(e) = self.index.entries.get(id as usize) else { return };
                    let selected = self.selected.contains(&id);
                    for (i, col) in cols.iter().enumerate() {
                        row.col(|ui| {
                            self.paint_row_bg(ui, i, n_cols, selected, table_x);
                            self.cell(ui, col, e);
                        });
                    }
                    let resp = row.response();
                    // Screen readers hear the name, the folder and whether the row is selected.
                    resp.widget_info(|| {
                        let name = format!("{}, in {}", self.index.name(e), self.index.dir_path(e));
                        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, name)
                    });
                    if resp.has_focus() {
                        let band = resp.rect.shrink2(Vec2::new(ROW_INSET, 0.0));
                        ui_focus(&resp, band, self.pal.accent);
                    }
                    if resp.drag_started_by(egui::PointerButton::Primary) {
                        actions.push(RowAction::DragOut(id));
                    } else if resp.double_clicked() {
                        actions.push(RowAction::Open(id));
                    } else if resp.clicked() || resp.secondary_clicked() {
                        let m = resp.ctx.input(|i| i.modifiers);
                        if !(resp.secondary_clicked() && selected) {
                            actions.push(RowAction::Click { row: r, id, ctrl: m.command, shift: m.shift });
                        }
                    }
                    resp.context_menu(|ui| context_menu(ui, id, actions));
                });
            });
    }

    /// Rounded selection / hover band across the row, inset at both ends.
    fn paint_row_bg(&self, ui: &mut egui::Ui, i: usize, n: usize, selected: bool, table_x: egui::Rangef) {
        let r = ui.max_rect();
        // Pointer Y lights the whole row, even when the pointer is on another cell of that row.
        // The top-most layer check keeps the band off rows covered by Options, menus and other popups.
        let hovered = ui
            .input(|inp| inp.pointer.hover_pos())
            .is_some_and(|p| r.y_range().contains(p.y) && table_x.contains(p.x) && ui.ctx().layer_id_at(p) == Some(ui.layer_id()));
        if !(selected || hovered) {
            return;
        }
        let first = i == 0;
        let last = i + 1 == n;
        let radius = CornerRadius {
            nw: if first { 6 } else { 0 },
            sw: if first { 6 } else { 0 },
            ne: if last { 6 } else { 0 },
            se: if last { 6 } else { 0 },
        };
        let mut band = r.shrink2(Vec2::new(0.0, 0.5));
        if first {
            band.min.x += ROW_INSET;
        }
        if last {
            band.max.x -= ROW_INSET;
        }
        let fill = if selected { self.pal.sel } else { self.pal.hover };
        ui.painter().rect_filled(band, radius, fill);
    }

    fn cell(&self, ui: &mut egui::Ui, col: &Col, e: &Entry) {
        let pal = self.pal;
        match col.key {
            SortKey::Name => {
                ui.add_space(INDENT);
                draw_icon(ui, e, self.index.extension(e), &pal, self.icons);
                ui.add_space(10.0);
                let job = name_job(self.index.name(e), self.terms, theme::regular(13.0), &pal);
                ui.add(egui::Label::new(job).truncate().selectable(false));
            }
            SortKey::Path => {
                ui.add_space(12.0);
                // Long folders lose their middle, so the drive and the nearest folders stay readable.
                let full = self.index.dir_path(e);
                let font = theme::regular(12.5);
                let avail = (ui.available_width() - 8.0).max(24.0);
                let short = ui.fonts(|f| middle_ellipsis(full, avail, |t| f.layout_no_wrap(t.to_string(), font.clone(), pal.dim).size().x));
                let cut = short != full;
                let resp = ui.add(egui::Label::new(RichText::new(short).font(font).color(pal.dim)).truncate().selectable(false));
                if cut {
                    resp.on_hover_text(full);
                }
            }
            key => {
                let (text, font) = match key {
                    SortKey::Size => (size_text(e.size, e.is_dir()), theme::regular(12.5)),
                    SortKey::Extension => (self.index.extension(e).to_lowercase(), theme::regular(12.5)),
                    SortKey::Modified => (format_filetime(e.mtime()), theme::regular(12.5)),
                    SortKey::Created => (format_filetime(e.ctime()), theme::regular(12.5)),
                    _ => (attrib_text(e.attrs), theme::mono(12.0)),
                };
                let layout = if col.right { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
                ui.with_layout(layout, |ui| {
                    ui.add_space(if col.right { 16.0 } else { 12.0 });
                    ui.add(egui::Label::new(RichText::new(text).font(font).color(pal.dim)).selectable(false));
                });
            }
        }
    }
}

impl TableView<'_> {
    /// Width the Name column needs for the first rows of the results: padding, icon and the widest name.
    fn fit_name_width(&self, ui: &egui::Ui) -> f32 {
        let font = theme::regular(13.0);
        let widest = ui.fonts(|f| {
            self.ids
                .iter()
                .take(200)
                .filter_map(|&id| self.index.entries.get(id as usize))
                .map(|e| f.layout_no_wrap(self.index.name(e).to_string(), font.clone(), Color32::WHITE).size().x)
                .fold(0.0_f32, f32::max)
        });
        INDENT + 16.0 + 10.0 + widest + 18.0
    }
}

/// Shorten a folder path to fit `max_w` by dropping folders from the middle:
/// `C:\Users\ana\Projects\Client\2024\Reports` becomes `C:\Users\…\2024\Reports`.
/// The first part (drive or share) and the last folder always stay; if even that is too wide,
/// the label's own end truncation takes over.
pub fn middle_ellipsis(path: &str, max_w: f32, width: impl Fn(&str) -> f32) -> String {
    if width(path) <= max_w {
        return path.to_string();
    }
    let sep = if path.contains('\\') { "\\" } else { "/" };
    let unc = path.starts_with("\\\\");
    let body = if unc { &path[2..] } else { path };
    let lead = if unc {
        "\\\\"
    } else if body.starts_with('/') {
        "/"
    } else {
        ""
    };
    let parts: Vec<&str> = body.split(sep).filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 {
        return path.to_string();
    }
    let head_n = if unc { 2.min(parts.len() - 1) } else { 1 };
    let join = |head: usize, tail: usize| {
        let mut out = String::from(lead);
        out.push_str(&parts[..head].join(sep));
        out.push_str(sep);
        out.push('…');
        out.push_str(sep);
        out.push_str(&parts[parts.len() - tail..].join(sep));
        out
    };
    // Keep as many trailing folders as fit, then add leading ones back while there is room.
    let max_tail = parts.len() - head_n;
    let mut tail = 1;
    while tail < max_tail && width(&join(head_n, tail + 1)) <= max_w {
        tail += 1;
    }
    if tail == max_tail {
        return path.to_string();
    }
    let mut head = head_n;
    while head + tail < parts.len() - 1 && width(&join(head + 1, tail)) <= max_w {
        head += 1;
    }
    join(head, tail)
}

fn context_menu(ui: &mut egui::Ui, id: u32, actions: &mut Vec<RowAction>) {
    crate::widgets::menu_rows(ui);
    ui.set_min_width(230.0);
    let mut item = |ui: &mut egui::Ui, label: &str, shortcut: &str, strong: bool, act: RowAction| {
        let text = if strong { RichText::new(label).strong() } else { RichText::new(label) };
        if ui.add(egui::Button::new(text).shortcut_text(shortcut)).clicked() {
            actions.push(act);
            ui.close_menu();
        }
    };
    item(ui, "Open", "Enter", true, RowAction::Open(id));
    item(ui, "Open with\u{2026}", "", false, RowAction::OpenWith(id));
    item(ui, "Open path", "", false, RowAction::OpenPath(id));
    let custom = crate::custom::names();
    if !custom.is_empty() {
        ui.separator();
        for (n, name) in custom.iter().enumerate() {
            item(ui, name, "", false, RowAction::Custom(id, n));
        }
    }
    ui.separator();
    item(ui, "Copy file(s)", "", false, RowAction::CopyFiles(id));
    item(ui, "Copy full name", "Ctrl+C", false, RowAction::CopyFull(id));
    item(ui, "Copy name", "", false, RowAction::CopyName(id));
    item(ui, "Copy path", "", false, RowAction::CopyPath(id));
    ui.separator();
    item(ui, "Copy to\u{2026}", "", false, RowAction::CopyTo(id));
    item(ui, "Move to\u{2026}", "", false, RowAction::MoveTo(id));
    item(ui, "Zip selected\u{2026}", "", false, RowAction::Zip(id));
    item(ui, "Batch rename\u{2026}", "", false, RowAction::BatchRename(id));
    ui.separator();
    item(ui, "Rename\u{2026}", "F2", false, RowAction::Rename(id));
    item(ui, "Delete (Recycle Bin)", "Del", false, RowAction::Delete(id));
    ui.separator();
    item(ui, "Properties", "Alt+Enter", false, RowAction::Properties(id));
}

/// The name with every search term marked.
pub(crate) fn name_job(name: &str, terms: &[String], font: egui::FontId, pal: &Pal) -> LayoutJob {
    let lower = name.to_ascii_lowercase();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for t in terms {
        if t.is_empty() {
            continue;
        }
        for (s, m) in lower.match_indices(t.as_str()) {
            ranges.push((s, s + m.len()));
        }
    }
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        match merged.last_mut() {
            Some(l) if s <= l.1 => l.1 = l.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    let plain = TextFormat { font_id: font.clone(), color: pal.text, ..Default::default() };
    let marked = TextFormat { font_id: font, color: pal.hl_ink, background: pal.hl, ..Default::default() };
    let mut job = LayoutJob::default();
    let mut at = 0;
    for (s, e) in merged {
        if !name.is_char_boundary(s) || !name.is_char_boundary(e) {
            continue;
        }
        if s > at {
            job.append(&name[at..s], 0.0, plain.clone());
        }
        job.append(&name[s..e], 0.0, marked.clone());
        at = e;
    }
    if at < name.len() {
        job.append(&name[at..], 0.0, plain);
    }
    job
}

/// The Windows shell icon for the file type (16x16), or a drawn folder / page when unavailable.
pub fn draw_icon(ui: &mut egui::Ui, e: &Entry, ext: &str, pal: &Pal, icons: &std::cell::RefCell<crate::icons::IconCache>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
    let key = if e.is_dir() { "<dir>".to_string() } else { ext.to_ascii_lowercase() };
    let tex = icons.borrow_mut().get(ui.ctx(), &key);
    if let Some(t) = tex {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(t.id(), rect, uv, Color32::WHITE);
        return;
    }
    let p = ui.painter();
    if e.is_dir() {
        let tab = Rect::from_min_max(rect.min + Vec2::new(0.0, 1.5), rect.min + Vec2::new(7.0, 5.0));
        let body = Rect::from_min_max(rect.min + Vec2::new(0.0, 3.5), rect.max - Vec2::new(0.0, 1.0));
        p.rect_filled(tab, 2.0, Color32::from_rgb(226, 160, 52));
        p.rect_filled(body, 2.5, Color32::from_rgb(251, 191, 74));
        return;
    }
    let page = Rect::from_min_max(rect.min + Vec2::new(2.5, 0.5), rect.max - Vec2::new(2.5, 0.5));
    let (fill, edge) =
        if pal.dark { (Color32::from_rgb(52, 56, 70), Color32::from_rgb(86, 92, 112)) } else { (Color32::WHITE, Color32::from_gray(170)) };
    p.rect_filled(page, 2.0, fill);
    p.rect_stroke(page, 2.0, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
    let band = match kind_of(ext) {
        Kind::Exe => Some(Color32::from_rgb(79, 129, 230)),
        Kind::Picture => Some(Color32::from_rgb(52, 180, 110)),
        Kind::Audio => Some(Color32::from_rgb(220, 90, 170)),
        Kind::Video => Some(Color32::from_rgb(150, 90, 230)),
        Kind::Archive => Some(Color32::from_rgb(214, 150, 50)),
        Kind::Document => Some(Color32::from_rgb(99, 130, 240)),
        Kind::Other => None,
    };
    if let Some(c) = band {
        let b = Rect::from_min_max(page.left_bottom() + Vec2::new(1.5, -5.5), page.right_bottom() - Vec2::new(1.5, 1.5));
        p.rect_filled(b, 1.5, c);
    }
}

/// Focus ring for a result row, drawn on the row's own layer.
fn ui_focus(resp: &egui::Response, band: egui::Rect, accent: egui::Color32) {
    resp.ctx.layer_painter(resp.layer_id).rect_stroke(band, 6.0, Stroke::new(2.0_f32, accent), egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::middle_ellipsis;

    fn w(t: &str) -> f32 {
        t.chars().count() as f32
    }

    #[test]
    fn short_paths_stay() {
        assert_eq!(middle_ellipsis(r"C:\Users\ana", 40.0, w), r"C:\Users\ana");
    }

    #[test]
    fn middle_is_dropped() {
        let p = r"C:\Users\ana\Projects\Client\2024\Reports";
        let s = middle_ellipsis(p, 26.0, w);
        assert!(s.starts_with(r"C:\") && s.ends_with(r"\Reports") && s.contains('…'), "{s}");
        assert!(w(&s) <= 26.0, "{s}");
    }

    #[test]
    fn unix_paths_keep_the_root() {
        let s = middle_ellipsis("/home/ana/projects/client/2024/reports", 26.0, w);
        assert!(s.starts_with("/home/") && s.contains("/…/") && s.ends_with("/reports"), "{s}");
    }

    #[test]
    fn share_keeps_server_and_share() {
        let p = r"\\fs01\finance\2024\Q3\close\working\final";
        let s = middle_ellipsis(p, 30.0, w);
        assert!(s.starts_with(r"\\fs01\finance\…"), "{s}");
        assert!(s.ends_with(r"\final"), "{s}");
    }
}
