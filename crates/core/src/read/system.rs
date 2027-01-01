//! Places that run programs by themselves, and settings that decide what Windows trusts.

use super::{why, Found, Outcome, NEEDS_ADMIN};
use crate::model::Item;
use crate::{re, reg};
use roxmltree::{Document, Node};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use windows::core::{Interface, BSTR, GUID, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler, TASK_ENUM_HIDDEN};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT};

pub fn startup(out: &mut Found) -> Outcome {
    for hive in ["HKLM", "HKCU"] {
        for middle in ["Software", r"Software\WOW6432Node"] {
            for last in ["Run", "RunOnce"] {
                run_key(out, &format!(r"{hive}\{middle}\Microsoft\Windows\CurrentVersion\{last}"))?;
            }
        }
    }
    for id in [&FOLDERID_Startup, &FOLDERID_CommonStartup] {
        if let Some(dir) = known_folder(id) {
            startup_folder(out, &dir);
        }
    }
    Ok(())
}
pub fn run_key(out: &mut Found, path: &str) -> Outcome {
    if let Some(key) = reg::open(path).map_err(why)? {
        for (name, command) in reg::values(&key) {
            out.add(Item::new("startup", format!(r"{path}\{name}"), name, &[("command", json!(command)), ("where", json!(path))]));
        }
    }
    Ok(())
}
pub fn startup_folder(out: &mut Found, dir: &Path) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !file.is_file() || name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let full = file.to_string_lossy();
        let mut command = format!("\"{full}\"");
        if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            if let Some((target, arguments)) = shortcut(&file) {
                command = format!("\"{target}\" {arguments}").trim().to_string();
            }
        }
        let label = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        out.add(Item::new("startup", full.clone(), label, &[("command", json!(command)), ("where", json!(dir.to_string_lossy()))]));
    }
}
pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: Windows allocates the text, which is copied and then freed once.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.0 as *const _));
        path
    }
}
fn shortcut(file: &Path) -> Option<(String, String)> {
    let text = |b: &[u16]| String::from_utf16_lossy(b).split('\0').next().unwrap_or("").to_string();
    // SAFETY: plain COM calls with buffers that live longer than the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(file), STGM_READ).ok()?;
        let (mut target, mut arguments) = ([0u16; 1024], [0u16; 2048]);
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
        let _ = link.GetArguments(&mut arguments);
        let target = text(&target);
        (!target.is_empty()).then(|| (target, text(&arguments)))
    }
}

// ---------------------------------------------------------------- Scheduled tasks

pub fn tasks(out: &mut Found) -> Outcome {
    let fail = |e: windows::core::Error| e.message();
    // SAFETY: plain COM calls on objects that stay alive while they are used.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(fail)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none).map_err(fail)?;
        let mut queue = VecDeque::from([service.GetFolder(&BSTR::from(r"\")).map_err(fail)?]);
        while let Some(folder) = queue.pop_front() {
            if task_folder(out, &folder, &mut queue).is_err() {
                out.skip("task");
            }
        }
    }
    Ok(())
}
/// SAFETY: needs COM on this thread.
unsafe fn task_folder(out: &mut Found, folder: &ITaskFolder, queue: &mut VecDeque<ITaskFolder>) -> windows::core::Result<()> {
    let folders = folder.GetFolders(0)?;
    for i in 1..=folders.Count()? {
        queue.push_back(folders.get_Item(&VARIANT::from(i))?);
    }
    let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0)?;
    for i in 1..=tasks.Count()? {
        let task = tasks.get_Item(&VARIANT::from(i))?;
        match task_from_xml(&String::from_utf16_lossy(&task.Path()?), &String::from_utf16_lossy(&task.Xml()?)) {
            Some(item) => out.add(item),
            None => out.skip("task"),
        }
    }
    Ok(())
}

pub(crate) fn named<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| n.is_element() && n.tag_name().name() == name)
}
pub(crate) fn inner(node: Node) -> String {
    node.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect()
}
pub fn task_from_xml(path: &str, xml: &str) -> Option<Item> {
    let doc = Document::parse(xml.trim_start_matches('\u{feff}')).ok()?;
    let task = doc.root_element();
    let inside = |outer: &'static str| named(task, outer).flat_map(|n| n.children()).filter(|n| n.is_element());
    let part = |node: Node, name: &'static str| named(node, name).next().map(inner).unwrap_or_default();
    let setting = |name: &str| inside("Settings").find(|n| n.tag_name().name() == name).map(inner).unwrap_or_default();
    let principal = |wanted: &[&str]| {
        inside("Principals")
            .flat_map(|p| p.children())
            .filter(|n| n.is_element() && wanted.contains(&n.tag_name().name()))
            .map(inner)
            .collect::<Vec<_>>()
            .join("; ")
    };
    let actions: Vec<String> = inside("Actions")
        .map(|a| match a.tag_name().name() {
            "Exec" => {
                let mut exe = part(a, "Command").trim_matches('"').to_string();
                if exe.contains(char::is_whitespace) {
                    exe = format!("\"{exe}\"");
                }
                format!("{exe} {}", part(a, "Arguments")).trim().to_string()
            }
            "ComHandler" => format!("component {}", part(a, "ClassId")),
            other => other.to_string(),
        })
        .collect();
    let triggers: BTreeSet<String> = inside("Triggers").map(|n| n.tag_name().name().trim_end_matches("Trigger").to_string()).collect();
    Some(Item::new(
        "task",
        path,
        path.trim_start_matches('\\'),
        &[
            ("command", json!(actions.join("; "))),
            ("triggers", json!(triggers.into_iter().collect::<Vec<_>>().join(", "))),
            ("account", json!(principal(&["UserId", "GroupId"]))),
            ("highest", json!(principal(&["RunLevel"]).eq_ignore_ascii_case("HighestAvailable"))),
            ("hidden", json!(setting("Hidden").eq_ignore_ascii_case("true"))),
            ("enabled", json!(!setting("Enabled").eq_ignore_ascii_case("false"))),
        ],
    ))
}

// ---------------------------------------------------------------- Services and drivers

pub fn services(out: &mut Found) -> Outcome {
    let root = reg::open(r"HKLM\SYSTEM\CurrentControlSet\Services").map_err(why)?.ok_or("the list of services is missing")?;
    for (name, key) in out.keys(&root, "service") {
        let Some(kind) = reg::number(&key, "Type") else { continue };
        // 0x80 marks per-user copies whose names change at every sign-in.
        if kind & 0x80 != 0 {
            continue;
        }
        let driver = kind & 0x0B != 0;
        let mut label = reg::text(&key, "DisplayName");
        if label.is_empty() || label.starts_with('@') {
            label = name.clone();
        }
        let start = match reg::number(&key, "Start").unwrap_or(3) {
            0 => "boot",
            1 => "system",
            2 => "automatic",
            3 => "on demand",
            4 => "disabled",
            _ => "",
        };
        let mut item = Item::new(
            if driver { "driver" } else { "service" },
            name,
            label,
            &[("command", json!(reg::text(&key, "ImagePath"))), ("start", json!(start))],
        );
        if !driver {
            item.detail.insert("account".into(), json!(reg::text(&key, "ObjectName")));
            // Windows shows a few of these only to administrators. The service itself is still listed.
            match reg::child(&key, "Parameters") {
                Ok(Some(p)) => {
                    item.detail.insert("library".into(), json!(reg::text(&p, "ServiceDll")));
                }
                Ok(None) => {}
                Err(_) => out.skip("service"),
            }
        }
        out.add(item);
    }
    Ok(())
}

// ---------------------------------------------------------------- WMI and Defender

type Row = HashMap<String, wmi::Variant>;
fn wmi_rows(namespace: &str, query: &str) -> Result<Vec<Row>, String> {
    let fail = |e: wmi::WMIError| {
        let text = e.to_string();
        // 0x80041003 and 0x80070005 both mean "access denied".
        if text.contains("80041003") || text.contains("80070005") {
            NEEDS_ADMIN.to_string()
        } else {
            text
        }
    };
    wmi::WMIConnection::with_namespace_path(namespace).map_err(fail)?.raw_query(query).map_err(fail)
}
fn string(row: &Row, name: &str) -> String {
    match row.get(name) {
        Some(wmi::Variant::String(s)) => s.clone(),
        _ => String::new(),
    }
}
pub fn wmi_triggers(out: &mut Found) -> Outcome {
    // Reading the class itself would name only the general kind, so each kind is asked for by itself.
    for kind in
        ["CommandLineEventConsumer", "ActiveScriptEventConsumer", "LogFileEventConsumer", "NTEventLogEventConsumer", "SMTPEventConsumer"]
    {
        for row in wmi_rows(r"ROOT\subscription", &format!("SELECT * FROM {kind}"))? {
            let name = string(&row, "Name");
            let mut item = Item::new("wmi", format!(r"{kind}\{name}"), name, &[("kind", json!(kind))]);
            for (from, to) in [
                ("CommandLineTemplate", "command"),
                ("ExecutablePath", "ExecutablePath"),
                ("ScriptText", "ScriptText"),
                ("ScriptFileName", "ScriptFileName"),
            ] {
                let text = string(&row, from);
                if !text.is_empty() {
                    item.detail.insert(to.into(), json!(text));
                }
            }
            out.add(item);
        }
    }
    for row in wmi_rows(r"ROOT\subscription", "SELECT * FROM __EventFilter")? {
        let name = string(&row, "Name");
        out.add(Item::new("wmi", format!(r"filter\{name}"), format!("{name} (event)"), &[("query", json!(string(&row, "Query")))]));
    }
    Ok(())
}
pub fn defender(out: &mut Found) -> Outcome {
    let rows = wmi_rows(r"ROOT\Microsoft\Windows\Defender", "SELECT * FROM MSFT_MpPreference")?;
    let Some(row) = rows.first() else { return Err("Microsoft Defender did not answer".into()) };
    for kind in ["Path", "Extension", "Process", "IpAddress"] {
        if let Some(wmi::Variant::Array(list)) = row.get(&format!("Exclusion{kind}")) {
            for value in list {
                let wmi::Variant::String(value) = value else { continue };
                // Without administrator rights Defender answers "N/A: Must be an administrator".
                if value.starts_with("N/A") {
                    return Err(NEEDS_ADMIN.into());
                }
                if !value.is_empty() {
                    out.add(Item::new("defender", format!(r"{kind}\{value}"), value, &[("kind", json!(kind.to_lowercase()))]));
                }
            }
        }
    }
    if matches!(row.get("DisableRealtimeMonitoring"), Some(wmi::Variant::Bool(true))) {
        out.add(Item::new("defender", "realtime", "Real-time protection is turned off", &[("kind", json!("setting"))]));
    }
    Ok(())
}

// ---------------------------------------------------------------- Sensitive settings

pub fn hijacks(out: &mut Found) -> Outcome {
    const WINLOGON: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon";
    const WINDOWS: &str = r"Microsoft\Windows NT\CurrentVersion\Windows";
    const CONTROL: &str = r"HKLM\SYSTEM\CurrentControlSet\Control";
    for (path, name) in [
        (format!(r"HKLM\{WINLOGON}"), "Shell"),
        (format!(r"HKLM\{WINLOGON}"), "Userinit"),
        (format!(r"HKCU\{WINLOGON}"), "Shell"),
        (format!(r"HKLM\SOFTWARE\{WINDOWS}"), "AppInit_DLLs"),
        (format!(r"HKLM\SOFTWARE\WOW6432Node\{WINDOWS}"), "AppInit_DLLs"),
        (format!(r"{CONTROL}\Lsa"), "Security Packages"),
        (format!(r"{CONTROL}\Lsa"), "Notification Packages"),
        (format!(r"{CONTROL}\Session Manager"), "BootExecute"),
    ] {
        if let Some(key) = reg::open(&path).map_err(why)? {
            let value = reg::text(&key, name);
            if !value.is_empty() {
                out.add(Item::new("hijack", format!(r"{path}\{name}"), name, &[("value", json!(value)), ("where", json!(path))]));
            }
        }
    }
    for view in ["SOFTWARE", r"SOFTWARE\WOW6432Node"] {
        let path = format!(r"HKLM\{view}\Microsoft\Windows NT\CurrentVersion\Image File Execution Options");
        let Some(root) = reg::open(&path).map_err(why)? else { continue };
        for (name, key) in out.keys(&root, "hijack") {
            let value = reg::text(&key, "Debugger");
            if !value.is_empty() {
                out.add(Item::new(
                    "hijack",
                    format!(r"{path}\{name}"),
                    format!("{name} is replaced by another program"),
                    &[("command", json!(value)), ("where", json!(path))],
                ));
            }
        }
    }
    Ok(())
}
pub fn certificates(out: &mut Found) -> Outcome {
    for (place, machine) in [("LocalMachine", true), ("CurrentUser", false)] {
        for c in crate::trust::roots(machine)? {
            out.add(Item::new(
                "cert",
                format!(r"{place}\{}", c.thumbprint),
                c.label,
                &[
                    ("subject", json!(c.subject)),
                    ("expires", json!(c.expires)),
                    ("store", json!(place)),
                    ("thumbprint", json!(c.thumbprint)),
                ],
            ));
        }
    }
    Ok(())
}
pub fn path(out: &mut Found) -> Outcome {
    for (place, whose) in [(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "everyone"), (r"HKCU\Environment", "you")]
    {
        let Some(key) = reg::open(place).map_err(why)? else { continue };
        for entry in reg::text(&key, "Path").split(';').filter(|e| !e.trim().is_empty()) {
            out.add(Item::new("path", format!(r"{whose}\{}", entry.to_lowercase()), entry, &[("for", json!(whose))]));
        }
    }
    Ok(())
}

/// Finds the library behind a component id such as {23170F69-40C1-278A-1000-000100020000}.
pub fn component_file(clsid: &str) -> String {
    for root in [r"HKCU\Software\Classes", r"HKLM\Software\Classes", r"HKLM\Software\Classes\WOW6432Node"] {
        for kind in ["InprocServer32", "LocalServer32"] {
            let Some(key) = reg::find(&format!(r"{root}\CLSID\{clsid}\{kind}")) else { continue };
            // .NET add-ons name a Windows loader here and keep their own file in CodeBase.
            let own = reg::text(&key, "CodeBase");
            if !own.is_empty() {
                return local_path(&own);
            }
            let file = reg::text(&key, "");
            if !file.is_empty() {
                return file;
            }
        }
    }
    String::new()
}
/// file:///C:/My%20App/a.dll becomes C:\My App\a.dll
fn local_path(address: &str) -> String {
    let Some(rest) = re!("^file:/*").find(address).map(|m| &address[m.end()..]) else { return address.into() };
    let (bytes, mut out, mut i) = (rest.as_bytes(), vec![], 0);
    while i < bytes.len() {
        let code = (bytes[i] == b'%').then(|| rest.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).replace('/', "\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_understood() {
        let t = task_from_xml(r"\A\B", r#"<?xml version="1.0" encoding="UTF-16"?><Task xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers><LogonTrigger/><TimeTrigger/></Triggers><Principals><Principal><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><Hidden>true</Hidden></Settings><Actions><Exec><Command>C:\a b\c.exe</Command><Arguments>/q</Arguments></Exec></Actions></Task>"#).unwrap();
        assert_eq!(t.name, r"A\B");
        assert_eq!(t.text("command"), r#""C:\a b\c.exe" /q"#);
        assert_eq!(t.text("triggers"), "Logon, Time");
        assert_eq!([t.text("account"), t.text("highest"), t.text("hidden"), t.text("enabled")].join(" "), "S-1-5-18 True True True");
        assert!(task_from_xml(r"\x", "<Task>").is_none());
    }
    #[test]
    fn file_addresses_become_paths() {
        assert_eq!(local_path("file:///C:/My%20App/a.dll"), r"C:\My App\a.dll");
        assert_eq!(local_path(r"C:\x.dll"), r"C:\x.dll");
    }
}
