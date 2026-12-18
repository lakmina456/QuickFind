//! Search tests: tokens, sizes and whole searches over a small sample index.

use super::*;

#[test]
fn tokens() {
    assert_eq!(tokenize("a b|c"), vec![Tok::Word("a".into()), Tok::Word("b".into()), Tok::Or, Tok::Word("c".into())]);
    assert_eq!(tokenize("size:>1mb"), vec![Tok::Word("size:>1mb".into())]);
    assert_eq!(tokenize("!<a|b>"), vec![Tok::Not, Tok::Open, Tok::Word("a".into()), Tok::Or, Tok::Word("b".into()), Tok::Close]);
    assert_eq!(tokenize("\"my file\""), vec![Tok::Word("my file".into())]);
}
fn sample() -> Index {
    use crate::index::{NONE, NO_SIZE};
    let mut idx = Index::default();
    idx.set_dir(0, "C:".into());
    idx.set_dir(1, "C:\\Photos".into());
    let rows = [
        ("C:", NONE, 0, NO_SIZE),
        ("Photos", 0, 1, NO_SIZE),
        ("Holiday Beach.JPG", 1, NONE, 3 * 1024 * 1024),
        ("notes.txt", 0, NONE, 500),
        ("Café menu.pdf", 0, NONE, 20_000),
        ("beachball.png", 1, NONE, 0),
        ("prompt v2.md", 0, NONE, 10),
        ("resume_master_prompt.md", 0, NONE, 10),
        ("md_prompt.docx", 0, NONE, 10),
    ];
    for (name, dir, self_dir, size) in rows {
        let attrs = if self_dir != NONE { ATTR_DIRECTORY } else { 0 };
        let e = Entry::new(&mut idx.names, name, dir, self_dir, size, 0, 0, attrs);
        idx.entries.push(e);
    }
    idx.finalize();
    idx
}
fn names(q: &str, opts: Options) -> Vec<String> {
    let idx = sample();
    let q = compile(q, &opts).unwrap();
    idx.entries.iter().filter(|e| q.matches(&idx, e)).map(|e| idx.name(e).to_string()).collect()
}
#[test]
fn searches() {
    let o = Options::default();
    assert_eq!(names("beach", o), vec!["Holiday Beach.JPG", "beachball.png"]);
    assert_eq!(names("beach !png", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("notes | cafe", o), vec!["notes.txt", "Café menu.pdf"]);
    assert_eq!(names("ext:jpg;txt", o), vec!["Holiday Beach.JPG", "notes.txt"]);
    assert_eq!(names("*.png", o), vec!["beachball.png"]);
    assert_eq!(names("\"caf? *\"", o), vec!["Café menu.pdf"]);
    assert_eq!(names("*beach*", o), vec!["Holiday Beach.JPG", "beachball.png"]);
    assert_eq!(names("beach*.?pg", o), Vec::<String>::new());
    assert_eq!(names("holiday*.?pg", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("size:large", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("size:empty", o), vec!["beachball.png"]);
    assert_eq!(names("folder:", o), vec!["C:", "Photos"]);
    assert_eq!(names("photos\\ beach", o), vec!["Holiday Beach.JPG", "beachball.png"]);
    assert_eq!(names("pic: holiday", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("case:Beach", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("ww:beach", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("<notes|menu> ext:pdf", o), vec!["Café menu.pdf"]);
    assert_eq!(names("infolder:c:\\photos", o).len(), 2);
    assert_eq!(names("empty:", o), Vec::<String>::new());
    assert_eq!(names("regex:^b.*g$", o), vec!["beachball.png"]);
    let d = Options { diacritics: true, ..o };
    assert_eq!(names("cafe", d), Vec::<String>::new());
}
#[test]
fn remembered_parts() {
    let o = Options::default();
    // name and extension matched separately, not only as one run of text
    assert_eq!(names("prompt.md", o), vec!["prompt v2.md", "resume_master_prompt.md"]);
    assert_eq!(names("prompt.m", o), vec!["prompt v2.md", "resume_master_prompt.md"]);
    assert_eq!(names("master_prompt", o), vec!["resume_master_prompt.md"]);
    assert_eq!(names("prompt_master", o), vec!["resume_master_prompt.md"]);
    assert_eq!(names("prompt.png", o), Vec::<String>::new());
    assert_eq!(names("holiday.jpg", o), vec!["Holiday Beach.JPG"]);
    assert_eq!(names("case:Holiday.jpg", o), Vec::<String>::new());
    assert_eq!(split_parts("prompt"), None);
    assert_eq!(split_parts(".gitignore"), None);
}
#[test]
fn ranking() {
    let idx = sample();
    let rank = |q: &str, name: &str| {
        let q = compile(q, &Options::default()).unwrap();
        let e = idx.entries.iter().find(|e| idx.name(e) == name).unwrap();
        assert!(q.matches(&idx, e));
        q.rank(&idx, e)
    };
    assert_eq!(rank("notes.txt", "notes.txt"), 0);
    assert_eq!(rank("notes", "notes.txt"), 0);
    assert_eq!(rank("prompt", "prompt v2.md"), 1);
    assert_eq!(rank("prompt", "resume_master_prompt.md"), 2);
    assert_eq!(rank("prompt.md", "resume_master_prompt.md"), 2);
    assert_eq!(rank("prompt.md", "prompt v2.md"), 3);
    assert_eq!(rank("beach | cafe", "Café menu.pdf"), 1);
    assert_eq!(rank("prompt ext:md", "prompt v2.md"), 1);
}
#[test]
fn sizes() {
    assert_eq!(size_value("1mb"), Some((1048576 - 1023, 1048576)));
    assert_eq!(size_value("tiny"), Some((1, 10240)));
    assert_eq!(size_value("100"), Some((100, 100)));
}

#[test]
fn size_values() {
    const MB: u64 = 1024 * 1024;
    assert_eq!(size_value("empty"), Some((0, 0)));
    assert_eq!(size_value("large"), Some((MB + 1, 16 * MB)));
    assert_eq!(size_value("500"), Some((500, 500)));
    assert_eq!(size_value("1kb"), Some((1, 1024)));
    assert_eq!(size_value("1.5mb"), Some((MB + MB / 2 - 1023, MB + MB / 2)));
    assert_eq!(size_value("2 GB".to_ascii_lowercase().as_str()), Some((2 * 1024 * MB - 1023, 2 * 1024 * MB)));
    assert_eq!(size_value("12parsecs"), None);
    assert!(matches!(parse_size(">100mb"), Some(Term::Size(lo, u64::MAX)) if lo == 100 * MB + 1));
    assert!(matches!(parse_size("<1kb"), Some(Term::Size(0, 0))));
    assert!(matches!(parse_size("1mb..2mb"), Some(Term::Size(lo, hi)) if lo == MB - 1023 && hi == 2 * MB));
    assert!(matches!(parse_size("unknown"), Some(Term::SizeUnknown)));
}

#[test]
fn close_spellings() {
    let w = |t: &str| t.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(fuzzy_distance(&w("report"), "annual-report-final.docx"), Some(0));
    assert_eq!(fuzzy_distance(&w("anual report"), "annual-report-final.docx"), Some(1));
    assert_eq!(fuzzy_distance(&w("repotr"), "annual-report-final.docx"), Some(1));
    assert_eq!(fuzzy_distance(&w("anu"), "annual-report-final.docx"), Some(1));
    assert_eq!(fuzzy_distance(&w("invoce"), "invoice_2024.pdf"), Some(1));
    assert_eq!(fuzzy_distance(&w("budget"), "invoice_2024.pdf"), None);
    assert_eq!(fuzzy_distance(&w("cat"), "dog.txt"), None);
}

#[test]
fn fuzzy_only_for_plain_words() {
    let o = Options::default();
    assert_eq!(compile("anual report", &o).unwrap().fuzzy_words(), Some(vec!["anual".to_string(), "report".to_string()]));
    assert!(compile("*.pdf", &o).unwrap().fuzzy_words().is_none());
    assert!(compile("report ext:pdf", &o).unwrap().fuzzy_words().is_none());
    assert!(compile("a | b", &o).unwrap().fuzzy_words().is_none());
    assert!(compile("ab", &o).unwrap().fuzzy_words().is_none());
}

#[test]
fn lengths_in_several_forms() {
    assert_eq!(duration_value("90"), Some((90, 90)));
    assert_eq!(duration_value("5min"), Some((300, 300)));
    assert_eq!(duration_value("1h"), Some((3600, 3600)));
    assert_eq!(duration_value("3:07"), Some((187, 187)));
    assert_eq!(duration_value("1:02:03"), Some((3723, 3723)));
    assert_eq!(duration_value("soon"), None);
    assert_eq!(parse_compare(">3:00", duration_value), Some((181, u64::MAX)));
}

#[test]
fn file_details_never_match_without_them() {
    // The sample files are not on disk, so no details can be read and nothing matches.
    assert!(names("width:>100", Options::default()).is_empty());
    assert!(names("dimensions:>=1920x1080", Options::default()).is_empty());
    assert!(names("artist:nina", Options::default()).is_empty());
    // Other words still work beside a detail word that couldn't be read.
    assert_eq!(names("beach | duration:>1m", Options::default()), vec!["Holiday Beach.JPG", "beachball.png"]);
}
