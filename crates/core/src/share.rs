//! A copy of a result without private details, so that people can ask for help with it.

use crate::explain::program_of;
use crate::model::{Finding, Kind, Mode};
use crate::result::Outcome;
use crate::text::{clean, file_name, is_runner};
use crate::{re, reg};
use fancy_regex::Regex;
use std::env;
use std::sync::OnceLock;

/// Names that say nothing about a person. Replacing them would only garble the text.
const COMMON: &[&str] = &[
    "user",
    "users",
    "admin",
    "administrator",
    "owner",
    "public",
    "default",
    "default user",
    "all users",
    "guest",
    "home",
    "desktop",
    "laptop",
    "windows",
    "microsoft",
    "workgroup",
    "azuread",
    "system",
];

pub struct Hider {
    rules: Vec<(Regex, String)>,
    names: Vec<(Regex, &'static str)>,
}

fn rule(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}
/// These never change, so they are prepared once.
fn fixed_rules() -> &'static [(Regex, &'static str)] {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        let secret = r"[\w-]*(?:password|passwd|token|secret|api[-_]?key)[\w-]*";
        vec![
            (rule(r"(?<=//)[^/\s@]+@"), "[hidden]@"),
            (rule(&format!(r#"(?i)({secret}["']?\s*[=:]\s*|(?:(?<=^)|(?<=\s))[-/]+{secret}\s+)("[^"]*"|'[^']*'|[^\s"']+)"#)), "${1}[hidden]"),
            (rule(r"[\w.+-]+@[\w-]+(\.[\w-]+)+"), "[email]"),
            (rule(r"S-1-(5-21|12-1)(-\d+)+"), "S-1-${1}-[hidden]"),
            (rule(r#"(?i)([\\/]Users[\\/]+)(?!(?:Public|Default|Default User|All Users)(?:[\\/"\s]|$))[^\\/:*?"<>|\r\n]+"#), "${1}[user]"),
            (rule(r#"(?i)(OneDrive - )[^\\/:*?"<>|\r\n]+"#), "${1}[organisation]"),
            // Folder names can be private. The file name stays, because it is needed to understand the finding.
            (rule(r#"(?i)([\\/](?:Documents|Desktop|Downloads|Pictures|Videos|Music|OneDrive[^\\/"]*)[\\/]+)(?:[^\\/:*?"<>|\r\n]*[^\\/:*?"<>|\s][\\/]+)+"#), r"${1}[folder]\"),
            (rule(r#"(?<![\\\w:])\\\\(?![?.]\\)[^\\/\s"]+\\"#), r"\\[server]\"),
        ]
    })
}

impl Hider {
    /// Collects the names to replace: from this PC, and from the paths in the text, which may come from another PC.
    pub fn new(text: &str) -> Self {
        let var = |n: &str| env::var(n).unwrap_or_default();
        let mut people = vec![var("USERNAME"), file_name(&var("USERPROFILE")).to_string()];
        // The full name shown on the sign-in screen.
        if let Some(key) = reg::find(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI") {
            people.push(reg::text(&key, "LastLoggedOnDisplayName"));
        }
        people.extend(re!(r#"[\\/]Users[\\/]+([^\\/:*?"<>|\r\n]+)[\\/]"#).captures_iter(text).map(|c| c[1].to_string()));
        Self::with(&people, &[var("COMPUTERNAME"), var("USERDOMAIN"), var("USERDNSDOMAIN")])
    }
    pub fn with(people: &[String], computers: &[String]) -> Self {
        let mut found: Vec<(String, &'static str, bool)> = vec![];
        let mut add = |name: &str, put, any_case| {
            let name = name.trim();
            if name.chars().count() >= 3
                && !COMMON.contains(&name.to_lowercase().as_str())
                && !found.iter().any(|f| f.0 == name && f.2 == any_case)
            {
                found.push((name.into(), put, any_case));
            }
        };
        for person in people {
            add(person, "[user]", true);
            // First and last names also appear alone. These must match exactly, because "will" is a word, too.
            if person.trim().contains(char::is_whitespace) {
                person.split_whitespace().for_each(|part| add(part, "[user]", false));
            }
        }
        computers.iter().for_each(|pc| add(pc, "[PC]", true));
        // Longest first, so that no half of a name is left over.
        found.sort_by_key(|f| std::cmp::Reverse(f.0.chars().count()));
        let names = found
            .iter()
            .map(|(n, put, any)| {
                (rule(&format!(r"{}(?<![\p{{L}}\p{{N}}]){}(?![\p{{L}}\p{{N}}])", if *any { "(?i)" } else { "" }, regex::escape(n))), *put)
            })
            .collect();

        // Personal folders that were moved out of the user's folder.
        use windows::Win32::UI::Shell as s;
        let places = [
            (&s::FOLDERID_Documents, "\\Documents"),
            (&s::FOLDERID_Desktop, "\\Desktop"),
            (&s::FOLDERID_Pictures, "\\Pictures"),
            (&s::FOLDERID_Videos, "\\Videos"),
            (&s::FOLDERID_Music, "\\Music"),
            (&s::FOLDERID_Profile, ""),
        ];
        let rules = places
            .iter()
            .filter_map(|(id, name)| Some((crate::read::system::known_folder(id)?.to_string_lossy().into_owned(), name)))
            .filter(|(path, _)| !re!(r"^[A-Z]:\\Users\\").is_match(path))
            .map(|(path, name)| (rule(&format!(r#"(?i){}(?![^\\/"\s])"#, regex::escape(&path))), format!(r"C:\Users\[user]{name}")))
            .collect();
        Hider { rules, names }
    }
    pub fn hide(&self, text: &str) -> String {
        let mut out = text.to_string();
        // If a rule ever fails on a strange text, the whole line goes. Leaking it would be worse.
        let mut apply = |r: &Regex, put: &str| match r.try_replacen(&out, 0, put) {
            Ok(t) => out = t.into_owned(),
            Err(_) => out = "[hidden]".into(),
        };
        self.rules.iter().for_each(|(r, put)| apply(r, put));
        fixed_rules().iter().for_each(|(r, put)| apply(r, put));
        self.names.iter().for_each(|(r, put)| apply(r, put));
        out
    }
}

/// Plain text, because it can be pasted anywhere and is easy to check first.
pub fn share_text(o: &Outcome) -> String {
    let mut lines = vec![o.heading()];
    if o.mode == Mode::Check {
        lines.push(o.intro());
    }
    lines.extend(o.warnings.iter().map(|w| format!("Note: {w}")));
    for group in o.groups() {
        lines.extend([String::new(), format!("== {} ({})", group.title, group.findings.len())]);
        for f in group.findings.iter().map(|i| &o.findings[*i]) {
            lines.extend([String::new(), format!("{}, {}: {}", f.label, f.status, f.name)]);
            if !f.publisher.is_empty() {
                lines.push(format!("  signed by {}", f.publisher));
            }
            lines.extend(f.clues.iter().map(|c| format!("  ! {c}")));
            // Long lists of ordinary entries would say a lot about a person and help nobody.
            if f.change != Kind::List {
                lines.extend(f.lines().iter().map(|l| format!("  {l}")));
            }
            if !f.link.is_empty() {
                lines.push(format!("  link: {}", f.link));
            }
        }
    }
    if o.findings.is_empty() {
        lines.extend([String::new(), o.nothing().into()]);
    }
    let hider = Hider::new(&lines.join("\n"));
    let mut out = vec![
        format!("Residue {}, copy for sharing", env!("CARGO_PKG_VERSION")),
        "User names, the PC name, account numbers, email addresses and personal folder names were replaced.".into(),
        "Read this before you post it. Residue cannot recognise every private detail, and the names of your programs are still here."
            .into(),
        String::new(),
    ];
    out.extend(lines.iter().map(|l| clean(&hider.hide(l), "?")));
    out.join("\r\n")
}

/// What to type into a search engine, without private details or random numbers.
pub fn search_words(f: &Finding, item: &crate::model::Item) -> String {
    const USEFUL: &[&str] =
        &["startup", "task", "service", "driver", "explorer", "file", "wmi", "hijack", "cert", "extension", "program", "app"];
    if !USEFUL.contains(&f.area.as_str()) || f.change == Kind::List {
        return String::new();
    }
    let mut words = vec![f.name.rsplit('\\').next().unwrap_or("").to_string()];
    if f.area != "file" {
        let program = program_of(item);
        let file = file_name(&program);
        if !file.is_empty() && !is_runner(file) && !file.eq_ignore_ascii_case("svchost.exe") && file != words[0] {
            words.push(file.into());
        }
    }
    let text = words.join(" ");
    let text = Hider::new(&text).hide(&text);
    let text = re!(r"\[[^\]]*\]|\{?[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\}?|S-1-[\d-]+|[^\p{L}\p{N} ._+&()-]").replace_all(&text, " ");
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect();
    if re!(r"\p{L}{2}").is_match(&text) {
        format!("{} Windows", text.trim())
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hide(text: &str) -> String {
        Hider::with(&["Maya O'Neil".into(), "maya".into()], &["BLUE-PC".into()]).hide(text)
    }
    #[test]
    fn private_details_are_replaced() {
        for (text, wanted) in [
            (r#""C:\Users\maya\AppData\Local\App\a.exe" /x"#, r#""C:\Users\[user]\AppData\Local\App\a.exe" /x"#),
            (r"C:\Users\Public\a.exe", r"C:\Users\Public\a.exe"),
            (r"C:\Users\someone else\Documents\Divorce papers\2026\tool.exe", r"C:\Users\[user]\Documents\[folder]\tool.exe"),
            ("BLUE-PC\\maya", "[PC]\\[user]"),
            ("hello O'Neil and MAYA", "hello [user] and [user]"),
            ("write to a.b@example.com", "write to [email]"),
            ("S-1-5-21-1-2-3-1001 S-1-5-18", "S-1-5-21-[hidden] S-1-5-18"),
            ("app.exe --token abc123 /x", "app.exe --token [hidden] /x"),
            ("app.exe api_key=\"a b\"", "app.exe api_key=[hidden]"),
            ("https://me:pw@host.example/x", "https://[hidden]@host.example/x"),
            (r"\\nas01\share\a.exe", r"\\[server]\share\a.exe"),
            (r"C:\OneDrive - Contoso\a.exe", r"C:\OneDrive - [organisation]\a.exe"),
            ("the mayan calendar", "the mayan calendar"),
        ] {
            assert_eq!(hide(text), wanted);
        }
    }
    #[test]
    fn ordinary_words_stay() {
        assert_eq!(
            Hider::with(&["Will Page".into(), "User".into()], &[]).hide("it will show a page to the user; Will"),
            "it will show a page to the user; [user]"
        );
    }
}
