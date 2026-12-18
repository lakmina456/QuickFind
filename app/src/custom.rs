//! Custom actions the user defines in Options, such as "Open in VS Code" running `code {path}`.
//! They show in the right-click menu and the command palette. Each is run directly, never through a
//! shell, and each word of the command is filled in on its own, so a file name can't add arguments.

use parking_lot::RwLock;

/// At most this many files are passed to one action at a time.
pub const MAX_FILES: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub command: String,
}

static ACTIONS: RwLock<Vec<Action>> = RwLock::new(Vec::new());

/// Parse a settings line "Name | command". Lines without both parts are ignored.
pub fn parse_line(line: &str) -> Option<Action> {
    let (name, command) = line.split_once('|')?;
    let (name, command) = (name.trim(), command.trim());
    if name.is_empty() || command.is_empty() {
        return None;
    }
    Some(Action { name: name.to_string(), command: command.to_string() })
}

/// Use these actions from now on. Policy `DisableCustomActions` empties the list.
pub fn set(lines: &[String]) {
    let list =
        if crate::policy::is_set("DisableCustomActions") { Vec::new() } else { lines.iter().filter_map(|l| parse_line(l)).collect() };
    *ACTIONS.write() = list;
}

pub fn names() -> Vec<String> {
    ACTIONS.read().iter().map(|a| a.name.clone()).collect()
}

/// Split a command into words. Double quotes keep spaces inside one word, as on the Windows
/// command line; the quotes themselves are removed.
fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in command.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// The program and its arguments for one file, with {path}, {folder}, {name} and {ext} filled in.
pub fn expand(command: &str, path: &str) -> Option<(String, Vec<String>)> {
    let p = std::path::Path::new(path);
    let folder = p.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let name = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let fill = |word: String| {
        // One pass, so a file name that itself contains "{name}" is left as it is.
        let mut out = String::new();
        let mut rest = word.as_str();
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            let hit = [("{path}", path), ("{folder}", &folder), ("{name}", &name), ("{ext}", &ext)]
                .into_iter()
                .find(|(t, _)| rest.starts_with(t));
            match hit {
                Some((t, v)) => {
                    out.push_str(v);
                    rest = &rest[t.len()..];
                }
                None => {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
        }
        out.push_str(rest);
        out
    };
    let mut w = words(command).into_iter().map(fill);
    let program = w.next()?;
    Some((program, w.collect()))
}

/// Run action `n` once for each path (at most [`MAX_FILES`]). Returns a line for the status bar.
pub fn run(n: usize, paths: &[String]) -> Result<String, String> {
    if crate::policy::is_set("DisableCustomActions") {
        return Err(crate::policy::note("DisableCustomActions"));
    }
    let Some(action) = ACTIONS.read().get(n).cloned() else { return Err("That action no longer exists.".into()) };
    let takes_file = ["{path}", "{folder}", "{name}", "{ext}"].iter().any(|t| action.command.contains(t));
    let targets: Vec<&str> = if takes_file { paths.iter().take(MAX_FILES).map(String::as_str).collect() } else { vec![""] };
    for path in &targets {
        let Some((program, args)) = expand(&action.command, path) else { return Err(format!("{} has no command.", action.name)) };
        let mut cmd = std::process::Command::new(&program);
        cmd.args(&args);
        if let Some(dir) = std::path::Path::new(path).parent().filter(|d| d.is_dir()) {
            cmd.current_dir(dir);
        }
        cmd.spawn().map_err(|e| format!("Could not run {}: {e}", action.name))?;
    }
    crate::applog::info(format!("custom action {:?} run on {} item(s)", action.name, targets.len()));
    Ok(if takes_file && paths.len() > MAX_FILES {
        format!("Ran {} on the first {MAX_FILES} of {} files", action.name, paths.len())
    } else {
        format!("Ran {}", action.name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_needs_a_name_and_a_command() {
        assert_eq!(parse_line(" VS Code | code {path} "), Some(Action { name: "VS Code".into(), command: "code {path}".into() }));
        assert_eq!(parse_line("no bar"), None);
        assert_eq!(parse_line(" | code"), None);
    }

    #[test]
    fn a_file_name_stays_one_argument() {
        let (prog, args) = expand(r#""C:\Program Files\Editor\ed.exe" --open {path} -t "{name}""#, "C:/a b/x; y & {name}.txt").unwrap();
        assert_eq!(prog, r"C:\Program Files\Editor\ed.exe");
        assert_eq!(args, vec!["--open".to_string(), "C:/a b/x; y & {name}.txt".to_string(), "-t".into(), "x; y & {name}.txt".into()]);
    }

    #[test]
    fn folder_and_extension_are_filled_in() {
        let (_, args) = expand("tool {folder} {ext}", "/home/u/photo.jpeg").unwrap();
        assert_eq!(args, vec!["/home/u".to_string(), "jpeg".into()]);
    }
}
