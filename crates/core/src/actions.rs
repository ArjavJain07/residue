//! Helps people act on a finding. Residue only opens the right place. The person decides what to do there.

use crate::model::{Finding, Item, Kind};
use crate::re;
use crate::read::files::files_of;
use crate::read::network::hosts_file;
use crate::share::search_words;
use crate::text::{file_name, is_runner};
use serde::Serialize;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Debug, Serialize)]
pub struct Action {
    /// "place", "file" or "search"
    pub kind: &'static str,
    pub label: &'static str,
    pub tip: String,
    #[serde(skip)]
    pub target: String,
    #[serde(skip)]
    pub arguments: String,
}

fn place(area: &str) -> Option<(&'static str, &'static str)> {
    Some(match area {
        "startup" => ("Open Startup apps", "ms-settings:startupapps"),
        "task" => ("Open Task Scheduler", "taskschd.msc"),
        "service" => ("Open Services", "services.msc"),
        "explorer" | "program" | "app" => ("Open installed apps", "ms-settings:appsfeatures"),
        "defender" => ("Open Windows Security", "windowsdefender://threatsettings"),
        "firewall" => ("Open firewall rules", "wf.msc"),
        "proxy" => ("Open proxy settings", "ms-settings:network-proxy"),
        "dns" => ("Open network settings", "ms-settings:network-status"),
        _ => return None,
    })
}

pub fn actions(f: &Finding) -> Vec<Action> {
    let mut out = vec![];
    let tip = "Opens the place in Windows where you can change this".to_string();
    let item = Item { area: f.area.clone(), id: f.id.clone(), name: f.name.clone(), detail: f.detail.clone(), ..Default::default() };
    if f.change != Kind::Removed {
        if let Some((label, target)) = place(&f.area) {
            out.push(Action { kind: "place", label, tip, target: target.into(), arguments: String::new() });
        } else if f.area == "cert" && f.change != Kind::List {
            let target = if f.text("store") == "CurrentUser" { "certmgr.msc" } else { "certlm.msc" };
            out.push(Action {
                kind: "place",
                label: "Open certificates",
                tip: "Opens the list of certificates in Windows".into(),
                target: target.into(),
                arguments: String::new(),
            });
        } else if f.area == "path" {
            out.push(Action {
                kind: "place",
                label: "Open environment variables",
                tip,
                target: "rundll32.exe".into(),
                arguments: "sysdm.cpl,EditEnvironmentVariables".into(),
            });
        }
    }
    if f.change == Kind::List {
        return out;
    }
    let folder = f.area == "folder";
    let mut paths = match f.area.as_str() {
        "hosts" => vec![hosts_file().to_string_lossy().into_owned()],
        "folder" => vec![f.name.clone()],
        _ => files_of(&item),
    };
    // Only paths on a drive: looking at a network path could already tell another computer who you are.
    paths.retain(|p| re!(r#"^[A-Z]:\\[^"]+$"#).is_match(p) && !crate::text::contains(p, r"\WindowsApps\") && Path::new(p).exists());
    if let Some(first) = paths.first() {
        // For a script, the script matters more than the Windows tool that runs it.
        let path = if is_runner(file_name(first)) { &paths[paths.len() - 1] } else { first };
        out.push(Action {
            kind: "file",
            label: if folder { "Show folder" } else { "Show file" },
            tip: format!("Shows it in File Explorer: {path}"),
            target: "explorer.exe".into(),
            arguments: format!("/select,\"{path}\""),
        });
    }
    let search = search_words(f, &item);
    if !search.is_empty() {
        out.push(Action {
            kind: "search",
            label: "Look it up online",
            tip: format!("Opens your browser and searches DuckDuckGo for: {search}"),
            target: format!("https://duckduckgo.com/?q={}", encode(&search)),
            arguments: String::new(),
        });
    }
    out
}
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Opens something the way a double-click does.
pub fn open(target: &str, arguments: &str) -> Result<(), String> {
    execute("", target, arguments)
}
/// Windows asks the person first.
pub fn open_as_admin(target: &str, arguments: &str) -> Result<(), String> {
    execute("runas", target, arguments)
}
fn execute(verb: &str, target: &str, arguments: &str) -> Result<(), String> {
    let (verb, file, parameters) = (HSTRING::from(verb), HSTRING::from(target), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        // No verb means the usual one, like a double-click.
        lpVerb: if verb.is_empty() { windows::core::PCWSTR::null() } else { windows::core::PCWSTR(verb.as_ptr()) },
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts live until the call returns, which SEE_MASK_NOASYNC makes wait for the start.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("Windows could not open it: {}", e.message()))
}
pub fn run(action: &Action) -> Result<(), String> {
    open(&action.target, &action.arguments)
}
