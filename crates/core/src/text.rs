//! Small helpers for paths, patterns and names.

use regex::Regex;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A regular expression that ignores case and is compiled once.
#[macro_export]
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::RegexBuilder::new($pattern).case_insensitive(true).build().expect("valid pattern"))
    }};
}

pub fn windows_dir() -> String {
    env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
}

/// Replaces %NAME% with the value of that variable, and leaves unknown names alone.
pub fn expand(text: &str) -> String {
    re!(r"%([^%]+)%").replace_all(text, |c: &regex::Captures| env::var(&c[1]).unwrap_or_else(|_| c[0].to_string())).into_owned()
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or("")
}

pub fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|s| s.eq_ignore_ascii_case(start))
}
pub fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

/// "*" stands for any text. Case does not matter.
pub fn like(text: &str, pattern: &str) -> bool {
    let (text, pattern) = (text.to_lowercase(), pattern.to_lowercase());
    let Some((start, rest)) = pattern.split_once('*') else { return text == pattern };
    let Some(mut left) = text.strip_prefix(start) else { return false };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let end = parts.pop().unwrap_or("");
    for part in parts {
        match left.find(part) {
            Some(at) => left = &left[at + part.len()..],
            None => return false,
        }
    }
    left.ends_with(end)
}

/// Windows programs whose job is to run something else.
pub fn is_runner(file: &str) -> bool {
    re!(r"^(powershell|pwsh|cmd|wscript|cscript|mshta|rundll32|regsvr32|bitsadmin|certutil)(\.exe)?$").is_match(file)
}

/// On a drive of this PC. Looking at a network path could already tell another computer who you are.
pub fn is_local(path: &str) -> bool {
    re!(r"^[A-Z]:\\").is_match(path)
}
pub fn file_exists(path: &str) -> bool {
    is_local(path) && Path::new(path).is_file()
}

/// Like typing the name in a terminal: looks through the PATH folders.
fn find_in_path(name: &str) -> Option<String> {
    static DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    let dirs = DIRS.get_or_init(|| env::var_os("PATH").map(|p| env::split_paths(&p).collect()).unwrap_or_default());
    let endings: &[&str] = if name.contains('.') { &[""] } else { &[".com", ".exe", ".bat", ".cmd"] };
    for dir in dirs {
        for ending in endings {
            let full = dir.join(format!("{name}{ending}"));
            let text = full.to_string_lossy();
            if file_exists(&text) {
                return Some(text.into_owned());
            }
        }
    }
    None
}

/// The program a command starts, in any of the ways Windows writes commands.
pub fn program_path(command: &str) -> String {
    let c = expand(command);
    let mut c = c.trim().to_string();
    if let Some(rest) = c.strip_prefix(r"\??\") {
        c = rest.to_string();
    }
    c = re!(r"^\\?SystemRoot\\").replace(&c, regex::NoExpand(&format!("{}\\", windows_dir()))).into_owned();
    c = re!(r"^system32\\").replace(&c, regex::NoExpand(&format!("{}\\System32\\", windows_dir()))).into_owned();
    if let Some(m) = re!(r#"^"([^"]+)""#).captures(&c) {
        c = m[1].to_string();
    } else if let Some(m) = re!(r"^(.+?\.(exe|sys|dll|bat|cmd|ps1|vbs|js|com|scr|lnk))(\s|,|;|$)").captures(&c) {
        c = m[1].to_string();
    } else {
        c = c.split_whitespace().next().unwrap_or("").to_string();
    }
    if !c.is_empty() && !c.contains(['\\', '/']) {
        if let Some(found) = find_in_path(&c) {
            c = found;
        }
    }
    c
}

/// Every file named in a command: the program itself, and any script or library handed to it.
pub fn files_in(text: &str) -> Vec<String> {
    let mut found = vec![program_path(text)];
    let full = expand(text);
    // The next character must not continue the name, as in "a.exe.config". This kind of check needs a second look at the text.
    for m in re!(r#"[A-Z]:\\[^"<>|:*?]+?\.(exe|dll|ps1|bat|cmd|vbs|js|hta)\b"#).find_iter(&full) {
        if !full[m.end()..].starts_with('.') {
            found.push(m.as_str().to_string());
        }
    }
    found
}

const COMMON: &str = "the and for app apps new pro inc ltd llc gmbh corp corporation company limited software soft technologies
    technology win windows microsoft msi exe com net www setup install installer uninstall update updater updates upgrade service
    services helper launcher desktop client tool tools free edition version release stable latest user users program programs files
    file data local roaming appdata common system bin run current machine control set default online offline full bit driver
    drivers runtime package redistributable arm arm64";

/// The words of a name that say something about whose it is.
pub fn words(text: &str) -> Vec<String> {
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    // Splits "VideoConverter" into two words. Case matters here.
    let split = SPLIT.get_or_init(|| Regex::new("([a-z])([A-Z])").expect("valid pattern"));
    let text = split.replace_all(text, "$1 $2").to_lowercase();
    let mut out: Vec<String> = vec![];
    for w in text.split(|c: char| !c.is_alphabetic()) {
        if w.chars().count() >= 3 && !COMMON.split_whitespace().any(|c| c == w) && !out.iter().any(|o| o == w) {
            out.push(w.to_string());
        }
    }
    out
}

/// Names come from other programs. Control characters must not reach a terminal or a page.
pub fn clean(text: &str, put: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{ad}' | '\u{e000}'..='\u{f8ff}')
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if hidden(c) {
            out.push_str(put)
        } else {
            out.push(c)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_ways_windows_writes_commands() {
        let win = windows_dir();
        for (command, wanted) in [
            (r#""C:\Program Files\A B\c.exe" /x"#, r"C:\Program Files\A B\c.exe".to_string()),
            (r"C:\Program Files\A B\c.exe -k net", r"C:\Program Files\A B\c.exe".into()),
            (r"\SystemRoot\System32\drivers\d.sys", format!(r"{win}\System32\drivers\d.sys")),
            (r"system32\drivers\d.sys", format!(r"{win}\System32\drivers\d.sys")),
            (r"\??\C:\x\d.sys", r"C:\x\d.sys".into()),
            (r"%SystemRoot%\system32\notepad.exe a", format!(r"{win}\system32\notepad.exe")),
            ("", String::new()),
        ] {
            assert!(program_path(command).eq_ignore_ascii_case(&wanted), "{command} became {}", program_path(command));
        }
        assert!(program_path("cmd /c dir").to_lowercase().ends_with(r"\system32\cmd.exe"));
    }
    #[test]
    fn finds_scripts_and_libraries_inside_commands() {
        let found = files_in(r#"powershell.exe -File "C:\my dir\job.ps1""#);
        assert_eq!(found[1], r"C:\my dir\job.ps1");
        assert_eq!(files_in(r"C:\a\b.exe.config x").len(), 1);
    }
    #[test]
    fn words_leave_out_common_ones() {
        assert_eq!(words("VideoConverter Setup x64"), ["video", "converter"]);
        assert_eq!(words("Notepad++ (ARM 64-bit)"), ["notepad"]);
    }
    #[test]
    fn stars_stand_for_any_text() {
        assert!(
            like("edgeupdatem", "EdgeUpdate*")
                && !like("my edgeupdate", "edgeupdate*")
                && like("a+b", "a+b")
                && like("one two three", "one*t*ee")
                && !like("ab", "ab*b")
        );
    }
    #[test]
    fn control_and_direction_characters_are_replaced() {
        assert_eq!(clean("a\u{1b}[31m\u{202e}b", "?"), "a?[31m?b");
    }
}
