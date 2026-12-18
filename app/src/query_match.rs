//! Matching one entry against a compiled search.

use super::*;

impl Query {
    pub fn matches(&self, idx: &Index, e: &Entry) -> bool {
        eval(&self.root, idx, e)
    }
}

impl Query {
    /// How well a matching entry fits the text typed (0 = best): exact name, name starts with it,
    /// name contains it, or only its parts are found (see `split_parts`). Searches with no text give 0.
    pub fn rank(&self, idx: &Index, e: &Entry) -> u8 {
        rank(&self.root, idx, e).unwrap_or(0)
    }
}

impl Query {
    /// The words to try with close spellings when a search finds almost nothing: only for searches
    /// made of plain words (no regex, wildcards, filters, case or path options).
    pub fn fuzzy_words(&self) -> Option<Vec<String>> {
        let mut out = Vec::new();
        if !plain_words(&self.root, &mut out) || out.is_empty() {
            return None;
        }
        let words: Vec<String> =
            out.iter().flat_map(|w| w.split(|c: char| !c.is_alphanumeric())).filter(|w| w.chars().count() >= 3).map(String::from).collect();
        (!words.is_empty()).then_some(words)
    }
}

fn plain_words(n: &Node, out: &mut Vec<String>) -> bool {
    match n {
        Node::And(v) => v.iter().all(|c| plain_words(c, out)),
        Node::Leaf { term: Term::Text(t), files_only: false, folders_only: false } if !t.case && !t.path => match &t.mode {
            TextMode::Contains(w) | TextMode::Parts { whole: w, .. } => {
                out.push(w.clone());
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// How far a folded name is from the typed words: each word must appear in the name, or be one
/// typo (two for words of 6 letters or more) away from one of the name's words or its start.
/// `None` when some word is too far. Lower is closer.
pub fn fuzzy_distance(words: &[String], name: &str) -> Option<u8> {
    let parts: Vec<&[u8]> = name.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(str::as_bytes).collect();
    let mut total = 0u8;
    for w in words {
        if name.contains(w.as_str()) {
            continue;
        }
        let w = w.as_bytes();
        let limit = if w.len() >= 6 { 2 } else { 1 };
        let best = parts
            .iter()
            .filter_map(|p| {
                let whole = if p.len().abs_diff(w.len()) <= limit { edits(w, p, limit) } else { None };
                let start = if p.len() > w.len() { edits(w, &p[..w.len()], limit) } else { None };
                whole.into_iter().chain(start).min()
            })
            .min()?;
        total = total.saturating_add(best as u8);
    }
    Some(total)
}

/// Edit distance (insert, delete, replace, swap two neighbours), or `None` once it passes `limit`.
fn edits(a: &[u8], b: &[u8], limit: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > limit {
        return None;
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > limit {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    (prev[m] <= limit).then_some(prev[m])
}

/// All words of an AND must fit, so the worst counts; any word of an OR may fit, so the best counts.
fn rank(n: &Node, idx: &Index, e: &Entry) -> Option<u8> {
    match n {
        Node::And(v) => v.iter().filter_map(|c| rank(c, idx, e)).max(),
        Node::Or(v) => v.iter().filter_map(|c| rank(c, idx, e)).min(),
        Node::Not(_) => None,
        Node::Leaf { term: Term::Text(t), .. } => text_rank(t, idx, e),
        Node::Leaf { .. } => None,
    }
}

fn text_rank(t: &TextTerm, idx: &Index, e: &Entry) -> Option<u8> {
    let (TextMode::Contains(n) | TextMode::Parts { whole: n, .. }) = &t.mode else { return None };
    let owned;
    let name: &str = if t.case || t.diacritics {
        owned = normalize(idx.name(e), t.case, t.diacritics);
        &owned
    } else {
        idx.fold(e)
    };
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    Some(if name == n || stem == n {
        0
    } else if name.starts_with(n.as_str()) {
        1
    } else if name.contains(n.as_str()) {
        2
    } else {
        3
    })
}

fn eval(n: &Node, idx: &Index, e: &Entry) -> bool {
    match n {
        Node::And(v) => v.iter().all(|c| eval(c, idx, e)),
        Node::Or(v) => v.iter().any(|c| eval(c, idx, e)),
        Node::Not(c) => !eval(c, idx, e),
        Node::Leaf { term, files_only, folders_only } => {
            let dir = e.is_dir();
            if (*files_only && dir) || (*folders_only && !dir) {
                return false;
            }
            term_match(term, idx, e)
        }
    }
}

fn term_match(t: &Term, idx: &Index, e: &Entry) -> bool {
    match t {
        Term::True => true,
        Term::Text(tt) => text_match(tt, idx, e),
        Term::Content(needle) => content_match(idx, e, needle),
        Term::Prop(t) => prop_match(idx, e, t),
        Term::Ext(list) => {
            let ext = idx.extension(e);
            !ext.is_empty() && list.iter().any(|x| x.eq_ignore_ascii_case(ext))
        }
        Term::Size(lo, hi) => !e.is_dir() && e.size >= *lo && e.size <= *hi,
        Term::SizeUnknown => e.is_dir(),
        Term::Date { created, lo, hi } => {
            let ft = if *created { e.ctime() } else { e.mtime() };
            if ft == 0 {
                return false;
            }
            let t = dates::filetime_to_unix(ft);
            t >= *lo && t < *hi
        }
        Term::InFolder(p) => idx.dir_fold(e) == p,
        Term::Len(lo, hi) => {
            let n = idx.name(e).chars().count() as u64;
            n >= *lo && n <= *hi
        }
        Term::Empty => e.is_dir() && e.children == 0 && e.attrs & ATTR_DIRECTORY != 0,
        Term::Attrib(a) => *a != 0 && e.attrs & a == *a,
    }
}

fn text_match(t: &TextTerm, idx: &Index, e: &Entry) -> bool {
    let default_norm = !t.case && !t.diacritics;
    let owned;
    let hay: &str = if t.path {
        owned = if default_norm {
            crate::index::join(idx.dir_fold(e), idx.fold(e))
        } else {
            normalize(&idx.full_path(e), t.case, t.diacritics)
        };
        &owned
    } else if default_norm {
        idx.fold(e)
    } else {
        owned = normalize(idx.name(e), t.case, t.diacritics);
        &owned
    };
    match &t.mode {
        TextMode::Contains(n) => hay.contains(n.as_str()),
        TextMode::Parts { whole, pieces, ext } => {
            hay.contains(whole.as_str())
                || (pieces.iter().all(|p| hay.contains(p.as_str()))
                    && ext.as_ref().is_none_or(|x| normalize(idx.extension(e), t.case, t.diacritics).starts_with(x.as_str())))
        }
        TextMode::Equals(n) => hay == n,
        TextMode::Starts(n) => hay.starts_with(n.as_str()),
        TextMode::Ends(n) => hay.ends_with(n.as_str()),
        TextMode::Word(n) => whole_word(hay, n),
        TextMode::Re(r) => r.is_match(hay),
        TextMode::Glob(p) => glob(p, hay.as_bytes()),
    }
}

/// `*` = any run of characters, `?` = exactly one character (UTF-8 aware).
fn glob(p: &[u8], s: &[u8]) -> bool {
    let char_len = |b: u8| match b {
        b if b < 0x80 => 1,
        b if b >= 0xF0 => 4,
        b if b >= 0xE0 => 3,
        _ => 2,
    };
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while si < s.len() {
        if pi < p.len() && p[pi] == b'?' {
            pi += 1;
            si += char_len(s[si]);
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some((pi, si));
            pi += 1;
        } else if pi < p.len() && p[pi] == s[si] {
            pi += 1;
            si += 1;
        } else if let Some((sp, ss)) = star {
            let next = ss + char_len(s[ss]);
            star = Some((sp, next));
            pi = sp + 1;
            si = next;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len() && si <= s.len()
}

fn whole_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = 0;
    while let Some(p) = hay[start..].find(needle) {
        let s = start + p;
        let e = s + needle.len();
        let before = hay[..s].chars().next_back().is_none_or(|c| !is_word(c));
        let after = hay[e..].chars().next().is_none_or(|c| !is_word(c));
        if before && after {
            return true;
        }
        start = s + hay[s..].chars().next().map_or(1, |c| c.len_utf8());
    }
    false
}

/// Does the file's text contain `needle` (lower-case)? Reads at most 2 MB; stops when a newer search began.
fn prop_match(idx: &Index, e: &Entry, t: &PropTest) -> bool {
    if e.is_dir() || !crate::props::has_props(idx.extension(e)) || crate::search::stale() {
        return false;
    }
    let Some(p) = crate::props::cached(&idx.full_path(e), e.mtime()) else { return false };
    let within = |v: u64, lo: u64, hi: u64| v > 0 && v >= lo && v <= hi;
    match t {
        PropTest::Width(lo, hi) => within(p.width as u64, *lo, *hi),
        PropTest::Height(lo, hi) => within(p.height as u64, *lo, *hi),
        PropTest::Duration(lo, hi) => within(p.duration, *lo, *hi),
        PropTest::Text(field, needle) => {
            let v = field(&p);
            !v.is_empty() && (needle.is_empty() || v.to_lowercase().contains(needle.as_str()))
        }
    }
}

fn content_match(idx: &Index, e: &Entry, needle: &str) -> bool {
    use std::io::Read;
    if e.is_dir() || e.size == 0 || crate::search::stale() {
        return false;
    }
    let path = idx.full_path(e);
    if let Some(found) = crate::content::lookup(&path, e.mtime(), needle) {
        return found;
    }
    if e.size > 2 * 1024 * 1024 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(&path) else { return false };
    let mut buf = Vec::with_capacity(e.size as usize);
    // The file may have grown since it was indexed; never read past the 2 MB limit.
    if f.by_ref().take(2 * 1024 * 1024).read_to_end(&mut buf).is_err() {
        return false;
    }
    let text = crate::content::decode_text(&buf);
    // Zero bytes left after decoding mean a binary file, not text.
    !text.contains('\0') && text.to_lowercase().contains(needle)
}
