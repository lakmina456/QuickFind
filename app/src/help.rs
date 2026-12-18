pub const SYNTAX: &str = "\
Operators
  space        AND
  |            OR
  !            NOT
  < >          Grouping
  \" \"          Exact phrase

Close spellings
  Plain words that find fewer than 3 files also
  show names one or two typos away.

Wildcards
  *            Zero or more characters
  ?            One character
  (a wildcard search matches the whole file name)

Modifiers  (add no in front to turn off, e.g. nocase:)
  case:        Match case
  diacritics:  Match accents
  file:        Files only
  folder:      Folders only
  path:        Match the full path
  regex:       Regular expression
  ww:          Whole words only
  wfn:         Whole file name
  startwith:   Names starting with text
  endwith:     Names ending with text

Functions
  ext:jpg;png          Extensions
  size:>10mb           Size (also tiny, small, medium,
                       large, huge, gigantic, a..b)
  dm:today             Date modified (yesterday, thisweek,
                       lastmonth, last3days, 2024-05, a..b)
  dc:2024              Date created
  infolder:C:\\Temp     Directly inside a folder
  len:>20              File name length
  attrib:H             Attributes (R H S D A C E)
  empty:               Empty folders
  dupe:                Names that appear more than once
  count:100            Show at most 100 results

File details (read from the file, so slower)
  dimensions:>=1920x1080  Picture or video size
  width:>4000  height:<500
  duration:>3:00       Song or video length (90, 5min)
  artist:  album:  author:  title:

Macros
  audio:  zip:  doc:  exe:  pic:  video:

Keys
  Ctrl+I case   Ctrl+B whole words   Ctrl+U path
  Ctrl+M accents   Ctrl+R regex   Ctrl+F search box
  Enter opens, Down moves into the list.
  Ctrl+C full path   Ctrl+Shift+C name   Ctrl+Alt+C folder
  Ctrl+Enter show in folder   Ctrl+Shift+Enter run as admin
  Ctrl+T new tab   Ctrl+W close tab   Ctrl+D bookmark   Ctrl+K palette
  Ctrl+1 to Ctrl+9 open saved searches (pinned first)
  Ctrl+Z undoes the last rename or move (when the list has focus)
  Double-click the Name or Location header to fit the columns.";

/// Searches offered on the welcome page, with what each finds.
pub const EXAMPLES: &[(&str, &str)] = &[
    ("*.pdf", "every PDF"),
    ("report dm:thisweek", "names with \"report\" changed this week"),
    ("size:>500mb", "files over 500 MB"),
    ("pic: holiday", "pictures with \"holiday\" in the name"),
    ("\\downloads\\ ext:zip", "zip files in any Downloads folder"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn examples_are_valid_searches() {
        for (q, _) in super::EXAMPLES {
            assert!(crate::query::compile(q, &crate::query::Options::default()).is_ok(), "{q}");
        }
    }
}
