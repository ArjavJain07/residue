//! Turns a bare entry into something a person can judge: what it is, who made it, and what stands out.

use crate::areas::area;
use crate::model::{Change, Finding, Installer, Item, Kind, Level};
use crate::read::files::RUNS_CODE;
use crate::read::system::component_file;
use crate::text::{self, file_name, is_runner, program_path, windows_dir, words};
use crate::trust::{Signers, State};
use crate::{re, reg};
use std::collections::BTreeMap;

/// What runs for this entry: a service may keep its real code in a library.
pub fn command_of(item: &Item) -> String {
    let library = item.text("library");
    let command = if library.is_empty() { item.text("command") } else { library };
    if text::starts_with(&command, "component ") {
        String::new()
    } else {
        command
    }
}
pub fn program_of(item: &Item) -> String {
    let command = command_of(item);
    if command.is_empty() {
        command
    } else {
        program_path(&command)
    }
}

pub struct KnownName {
    pub area: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub text: &'static str,
}
/// Explanations for well-known names. Each line is checked by a test.
pub fn known_names() -> impl Iterator<Item = KnownName> {
    include_str!("../names.txt").lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| {
        let mut p = l.splitn(4, '|').map(str::trim);
        Some(KnownName { area: p.next()?, name: p.next()?, maker: p.next()?, text: p.next()? })
    })
}

/// A reason to look closer. These are clues, not proof.
struct Clue {
    text: String,
    /// Many honest programs show this, too. One alone is worth knowing. Two together deserve a closer look.
    mild: bool,
}
fn strong(text: impl Into<String>) -> Clue {
    Clue { text: text.into(), mild: false }
}
fn mild(text: impl Into<String>) -> Clue {
    Clue { text: text.into(), mild: true }
}

/// The two "open a window here" menu items that come with Windows.
const WINDOWS_MENUS: [&str; 2] = [r#"cmd.exe /s /k pushd "%V""#, "powershell.exe -noexit -command Set-Location -literalPath '%V'"];

/// What is known about the installed program: its names, its maker and its folders.
#[derive(Default)]
pub struct Evidence {
    pub title: String,
    phrases: Vec<(String, Vec<String>)>,
    /// Path and program name.
    pub folders: Vec<(String, String)>,
    pub programs: Vec<String>,
    signer: String,
}
impl Evidence {
    pub fn gather(changes: &[Change], installer: Option<&Installer>) -> Self {
        let mut e = Evidence::default();
        let mut names: Vec<String> = vec![];
        if let Some(i) = installer {
            let stem = re!(r"\.[^.]*$").replace(&i.file, "").into_owned();
            names.extend([stem, i.product.clone(), i.company.clone(), i.signer.clone()]);
            e.title = if i.product.is_empty() { i.file.clone() } else { i.product.clone() };
            if !words(&i.signer).is_empty() {
                e.signer = i.signer.clone();
            }
        }
        let bare = |n: &str| re!(r"[\d.()]+").replace_all(n, "").to_lowercase();
        let programs = || changes.iter().filter(|c| c.item.area == "program");
        let removed: Vec<String> = programs().filter(|c| c.kind == Kind::Removed).map(|c| bare(&c.item.name)).collect();
        // A new entry that replaces an old one is an update, which often happens by itself.
        let added: Vec<&Item> =
            programs().filter(|c| c.kind == Kind::Added && !removed.contains(&bare(&c.item.name))).map(|c| &c.item).collect();
        for p in &added {
            names.extend([p.name.clone(), p.text("publisher")]);
            let folder = p.folder.as_deref().unwrap_or("").trim_end_matches('\\');
            let deep_enough = re!(r"^[A-Z]:\\[^\\]+\\[^\\]+").is_match(folder);
            let shared = re!(r"^[A-Z]:\\(Windows(\\|$)|Users\\[^\\]+$|Program Files[^\\]*\\Common Files$)").is_match(folder);
            if deep_enough && !shared {
                e.folders.push((folder.into(), p.name.clone()));
            }
        }
        // The name in the list of installed apps reads better than the installer's file name.
        if added.len() == 1 {
            e.title = added[0].name.clone();
        } else if e.title.is_empty() && !added.is_empty() {
            e.title = "the new programs".into();
        }
        for n in names {
            let w = words(&n);
            if !w.is_empty() && !e.phrases.iter().any(|p| p.0.eq_ignore_ascii_case(&n)) {
                e.phrases.push((n, w));
            }
        }
        e.programs = added.iter().map(|p| p.id.clone()).collect();
        e
    }

    /// Says why a change seems to belong to the installed program, or nothing.
    pub fn link(&self, item: &Item, publisher: &str) -> String {
        if self.title.is_empty() {
            return String::new();
        }
        if item.area == "program" && self.programs.contains(&item.id) {
            return "This program is new.".into();
        }
        let command = command_of(item);
        for (path, name) in &self.folders {
            let places = [format!("{}\\", program_of(item)), format!("{}\\", item.name), command.clone()];
            if places.iter().any(|p| text::contains(p, &format!("{path}\\"))) {
                return format!("It uses the folder of {name}.");
            }
        }
        if !publisher.is_empty() && publisher.eq_ignore_ascii_case(&self.signer) {
            return format!("Its file and the installer are both signed by {}.", publisher.trim_end_matches('.'));
        }
        // Other ids are registry paths, whose own words (such as WOW6432Node) would match by accident.
        let short = match item.area.as_str() {
            "service" | "driver" => item.id.clone(),
            _ if item.id.starts_with(r"app\") => item.text("package"),
            _ => String::new(),
        };
        let own = words(&format!("{} {short} {command}", item.name));
        let joined = words(&format!("{} {command}", item.name)).concat();
        for (phrase, wanted) in &self.phrases {
            // Every word must match, up to three. "Video" alone proves little about "Video Converter".
            let shared = wanted.iter().filter(|w| own.contains(w)).count();
            let together = wanted.concat();
            if shared >= wanted.len().min(3) || (together.chars().count() >= 6 && joined.contains(&together)) {
                return format!("Its name matches \"{phrase}\".");
            }
        }
        String::new()
    }
}

/// Is this one of the sensitive settings that every Windows PC has?
pub fn is_usual(item: &Item) -> bool {
    match item.area.as_str() {
        "wmi" => {
            (item.text("kind") == "NTEventLogEventConsumer" && item.name == "SCM Event Log Consumer")
                || item.text("query").eq_ignore_ascii_case("select * from MSFT_SCMEventLogEvent")
        }
        "hijack" => {
            let value = item.text("value");
            match item.name.as_str() {
                "Shell" => re!(r"^explorer\.exe$").is_match(&value),
                "Userinit" => re!(r"^(%SystemRoot%|[A-Z]:\\Windows)\\system32\\userinit\.exe,?$").is_match(&value),
                "BootExecute" => re!(r"^autocheck autochk (/q /v )?\*$").is_match(&value),
                "Security Packages" => {
                    re!(r#"^("")?$|^((kerberos|msv1_0|schannel|wdigest|tspkg|pku2u|cloudAP)[\s,;]*)+$"#).is_match(&value)
                }
                "Notification Packages" => re!(r"^((scecli|rassfm)[\s,;]*)+$").is_match(&value),
                _ => false,
            }
        }
        "cert" => crate::trust::is_known_root(&item.text("thumbprint")),
        _ => false,
    }
}

#[derive(Default)]
pub struct Explainer {
    pub signers: Signers,
}
impl Explainer {
    /// Hidden tasks and rundll32 are normal inside Windows. The name of a task proves nothing, so this checks the code it runs.
    pub fn is_windows_task(&self, item: &Item) -> bool {
        if item.area != "task" || !text::starts_with(&item.id, r"\Microsoft\Windows\") {
            return false;
        }
        let command = item.text("command");
        let system = |name: &str| format!(r"{}\System32\{name}", windows_dir());
        let mut code = if let Some(m) = re!(r"^component (\{[0-9a-f-]+\})$").captures(&command) {
            let file = component_file(&m[1]);
            // Some components have no file of their own, because a Windows service provides them.
            if file.is_empty() {
                return reg::find(&format!(r"HKCU\Software\Classes\CLSID\{}", &m[1])).is_none();
            }
            program_path(&file)
        } else if let Some(m) =
            re!(r#"^"?(%windir%|%SystemRoot%|[A-Z]:\\Windows)\\system32\\rundll32\.exe"?\s+(/d\s+)?([^\s,]+\.dll),\w+$"#).captures(&command)
        {
            text::expand(&m[3])
        } else {
            let program = program_path(&command);
            if is_runner(file_name(&program)) {
                return false;
            }
            let rest = re!(r#"^("[^"]+"|\S+)"#).replace(&command, "");
            let rest = re!("%(windir|SystemRoot)%").replace_all(&rest, "");
            // A Windows program that is given a file or an address may be running somebody else's code.
            if re!(r#"[\\%;]|//|\.[a-z]{2,4}(\s|"|$)"#).is_match(&rest) {
                return false;
            }
            program
        };
        if !code.contains(['\\', '/']) {
            code = system(&code);
        }
        self.signers.get(&code).valid().is_some_and(|n| re!(r"^Microsoft (Windows( Publisher)?|Corporation)$").is_match(n))
    }

    /// Looks up a name, and says whether the signature fits it.
    fn known(&self, item: &Item, program: &str) -> Option<(KnownName, String, bool)> {
        let file = file_name(program);
        // A shared Windows program says nothing about the code it is told to run.
        if file.is_empty() || is_runner(file) || file.eq_ignore_ascii_case("svchost.exe") {
            return None;
        }
        let name = if matches!(item.area.as_str(), "service" | "driver") { &item.id } else { &item.name };
        let known = known_names().find(|k| k.area == item.area && text::like(name, k.name))?;
        let signer = self.signers.get(program);
        let maker = signer.valid()?.to_string();
        // Microsoft also signs drivers of other companies. That signature does not mean Microsoft made them.
        let fits =
            text::starts_with(&maker, known.maker) && (known.maker != "Microsoft" || !text::contains(&maker, "Hardware Compatibility"));
        Some((known, maker, fits))
    }

    fn clues(&self, item: &Item) -> Vec<Clue> {
        let mut out = vec![];
        let command = command_of(item);
        let windows_own = self.is_windows_task(item) || (item.area == "explorer" && WINDOWS_MENUS.contains(&command.as_str()));
        if RUNS_CODE.contains(&item.area.as_str()) && !command.is_empty() {
            let program = program_path(&command);
            let file = file_name(&program);
            if re!(r"\\(Temp|Tmp|Downloads)\\|[A-Z]:\\Users\\Public\\|[A-Z]:\\(PerfLogs|\$Recycle\.Bin)\\")
                .is_match(&format!("{program} {command}"))
            {
                out.push(strong("It runs from a temporary or shared folder, where installed programs do not normally live."));
            }
            if is_runner(file) && !windows_own {
                out.push(mild(format!("It uses {file}, a Windows tool that can run other code. What matters is the rest of the command.")));
            }
            if re!(r"\s[-/]e[a-z]*\s+[A-Za-z0-9+/=]{20,}").is_match(&command) {
                out.push(strong("Part of the command is encoded, which hides what it does."));
            }
            if re!("https?://").is_match(&command) {
                out.push(mild("The command contains a web address, so it may download something."));
            }
            let in_windows = [windows_dir(), format!(r"{}\System32", windows_dir()), format!(r"{}\SysWOW64", windows_dir())]
                .iter()
                .any(|d| program.to_lowercase() == format!(r"{d}\{file}").to_lowercase());
            if re!(r"^(svchost|lsass|csrss|services|winlogon|explorer|smss|wininit)\.exe$").is_match(file)
                && text::is_local(&program)
                && !in_windows
            {
                out.push(strong(format!("It has the name of a Windows program ({file}) but is not in the Windows folder.")));
            }
            match self.signers.get(&program).state {
                State::None => out.push(mild("The file is not signed, so Windows cannot confirm who made it.")),
                State::Untrusted => out.push(mild("The file is signed, but Windows does not recognise who signed it.")),
                State::Bad(why) => out.push(strong(format!("The file's signature is not valid: {why}."))),
                _ => {}
            }
            // Other makers rename themselves now and then, so only Windows' own names are strict.
            if let Some((known, maker, false)) = self.known(item, &program) {
                if known.maker == "Microsoft" {
                    out.push(strong(format!(
                        "It uses the name of a part of Windows, but its file is signed by {}, not Microsoft.",
                        maker.trim_end_matches('.')
                    )));
                }
            }
        }
        if item.area == "app" && item.text("source") == "no signature found" {
            out.push(mild("Residue found no signature in its folder, so it cannot confirm who made it."));
        }
        if item.area == "task" && item.text("hidden") == "True" && !windows_own {
            out.push(mild("The task is marked as hidden, so Task Scheduler does not show it by default."));
        }
        if item.area == "defender"
            && re!(r"^[A-Z]:\\?$|^[A-Z]:\\(Users|Windows|ProgramData)\\?$|\\(Temp|Downloads)\\?$|^\.?(exe|dll|ps1|bat|cmd|js|vbs)$")
                .is_match(&item.name)
        {
            out.push(strong("This exception is very broad, so a lot could hide behind it."));
        }
        if item.text("forced") == "True" {
            out.push(mild(
                "It is installed by a policy, so the browser will not let you remove it. This is normal only on a work or school PC.",
            ));
        }
        if item.area == "hosts"
            && re!(
                r"(^|\.)(microsoft|windowsupdate|google|paypal|virustotal|malwarebytes|avast|kaspersky|bitdefender|eset|norton|mcafee)\."
            )
            .is_match(&item.name)
        {
            out.push(strong("It affects a security, update, payment or sign-in site."));
        }
        out
    }

    /// Clues for a file whose contents changed.
    fn file_clues(&self, change: &Change) -> Vec<Clue> {
        let new = change.item.fields();
        let mut old = new.clone();
        for f in &change.fields {
            old.insert(f.field.clone(), f.before.clone());
        }
        let get = |m: &BTreeMap<String, String>, n: &str| m.get(n).cloned().unwrap_or_default();
        let signer = self.signers.get(&get(&new, "command"));
        let maker = signer.valid().map(String::from).unwrap_or_else(|| get(&new, "maker"));
        let before = get(&old, "maker");
        let short = |n: &str| n.trim_end_matches('.').to_string();
        let mut out = vec![];
        if let State::Bad(why) = signer.state {
            out.push(strong(format!("The new file's signature is not valid: {why}.")));
        } else if !before.is_empty() && maker.is_empty() {
            out.push(strong(format!("The old file was signed by {}. The new one is not signed.", short(&before))));
        } else if !before.is_empty() && maker != before {
            out.push(strong(format!("The signature changed from {} to {}.", short(&before), short(&maker))));
        }
        if signer.state != State::Valid {
            let version = get(&new, "version");
            if !version.is_empty() && version == get(&old, "version") {
                out.push(strong("The contents changed but the version number did not, which is unusual for an update."));
            }
            if signer.state == State::None && text::starts_with(&get(&new, "command"), &format!("{}\\", windows_dir())) {
                out.push(strong("It is in the Windows folder but is not signed."));
            }
        }
        out
    }

    pub fn explain(&self, change: &Change, evidence: Option<&Evidence>) -> Finding {
        let item = &change.item;
        let about = area(&item.area);
        let (mut clues, mut level, mut publisher, mut known) = (vec![], Level::Info, String::new(), String::new());
        if change.kind != Kind::Removed {
            clues = if item.area == "file" { self.file_clues(change) } else { self.clues(item) };
            level = if clues.is_empty() { about.level } else { Level::High };
            let program = program_of(item);
            // Microsoft's signature on PowerShell says nothing about the script it is told to run.
            if !program.is_empty() && !is_runner(file_name(&program)) {
                publisher = self.signers.get(&program).valid().unwrap_or("").to_string();
            }
            if let Some((name, _, true)) = self.known(item, &program) {
                known = name.text.into();
            }
        }
        Finding {
            level,
            link: evidence.map(|e| e.link(item, &publisher)).unwrap_or_default(),
            change: change.kind,
            status: change.kind.word().into(),
            note: String::new(),
            area: item.area.clone(),
            label: about.label.into(),
            name: item.name.clone(),
            id: item.id.clone(),
            publisher,
            known,
            detail: item.detail.clone(),
            fields: change.fields.clone(),
            uses: item.uses.clone().unwrap_or_default(),
            mild: clues.iter().filter(|c| c.mild).count(),
            clues: clues.into_iter().map(|c| c.text).collect(),
            what: about.what.into(),
            why: about.why.into(),
            undo: about.undo.into(),
            attack: about.attack.into(),
            mark: String::new(),
            familiar: false,
        }
    }
}
