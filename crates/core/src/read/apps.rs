//! Installed programs, app packages and browser extensions.

use super::system::{inner, named};
use super::{why, Found, Outcome};
use crate::model::Item;
use crate::{re, reg, text, trust};
use roxmltree::{Document, Node};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::path::{Path, PathBuf};

pub fn programs(out: &mut Found) -> Outcome {
    for start in [r"HKLM\SOFTWARE", r"HKLM\SOFTWARE\WOW6432Node", r"HKCU\SOFTWARE"] {
        let path = format!(r"{start}\Microsoft\Windows\CurrentVersion\Uninstall");
        let Some(root) = reg::open(&path).map_err(why)? else { continue };
        for (name, key) in out.keys(&root, "program") {
            let label = reg::text(&key, "DisplayName");
            if label.is_empty() || reg::number(&key, "SystemComponent") == Some(1) {
                continue;
            }
            let mut item = Item::new(
                "program",
                format!(r"{path}\{name}"),
                label,
                &[("version", json!(reg::text(&key, "DisplayVersion"))), ("publisher", json!(reg::text(&key, "Publisher")))],
            );
            item.folder = Some(reg::text(&key, "InstallLocation").trim_matches('"').to_string());
            out.add(item);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Browser extensions

fn folders(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_dir()).collect()
}
fn last(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(std::fs::read_to_string(path).ok()?.trim_start_matches('\u{feff}')).ok()
}

pub fn extensions(out: &mut Found) -> Outcome {
    let place = |name: &str| PathBuf::from(env::var_os(name).unwrap_or_default());
    extensions_in(out, &place("LOCALAPPDATA"), &place("APPDATA"));
    for hive in ["HKLM", "HKCU"] {
        for policy in [r"Google\Chrome", r"Microsoft\Edge", r"BraveSoftware\Brave"] {
            let Some(key) = reg::open(&format!(r"{hive}\SOFTWARE\Policies\{policy}\ExtensionInstallForcelist")).map_err(why)? else {
                continue;
            };
            for (_, source) in reg::values(&key) {
                let id = source.split(';').next().unwrap_or("").to_string();
                out.add(Item::new(
                    "extension",
                    format!(r"forced\{hive}\{policy}\{source}"),
                    id,
                    &[("browser", json!(policy)), ("forced", json!(true)), ("source", json!(source))],
                ));
            }
        }
    }
    Ok(())
}
pub fn extensions_in(out: &mut Found, local: &Path, roaming: &Path) {
    for (browser, dir) in [("Chrome", r"Google\Chrome"), ("Edge", r"Microsoft\Edge"), ("Brave", r"BraveSoftware\Brave-Browser")] {
        for profile in folders(local.join(dir).join("User Data")) {
            for extension in folders(profile.join("Extensions")) {
                // Old versions can stay behind for a while. The newest one counts.
                let newest = folders(&extension)
                    .into_iter()
                    .map(|v| v.join("manifest.json"))
                    .filter(|m| m.is_file())
                    .max_by_key(|m| m.metadata().and_then(|d| d.modified()).ok());
                let Some(manifest) = newest else { continue };
                let (id, profile) = (last(&extension), last(&profile));
                let (mut label, mut permissions) = (id.clone(), String::new());
                match read_json(&manifest) {
                    Some(m) => {
                        if let Some(name) = m["name"].as_str().filter(|n| !text::starts_with(n, "__MSG_")) {
                            label = name.into();
                        }
                        permissions = ["permissions", "host_permissions"]
                            .iter()
                            .filter_map(|p| m[*p].as_array())
                            .flatten()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ");
                    }
                    None => out.skip("extension"),
                }
                out.add(Item::new(
                    "extension",
                    format!(r"{browser}\{profile}\{id}"),
                    label,
                    &[("browser", json!(browser)), ("profile", json!(profile)), ("id", json!(id)), ("permissions", json!(permissions))],
                ));
            }
        }
    }
    for profile in folders(roaming.join(r"Mozilla\Firefox\Profiles")) {
        let file = profile.join("extensions.json");
        if !file.is_file() {
            continue;
        }
        let Some(data) = read_json(&file) else {
            out.skip("extension");
            continue;
        };
        let profile = last(&profile);
        for a in data["addons"].as_array().into_iter().flatten().filter(|a| a["type"] == "extension" && a["location"] == "app-profile") {
            let id = a["id"].as_str().unwrap_or("");
            let label = a["defaultLocale"]["name"].as_str().unwrap_or(id);
            out.add(Item::new(
                "extension",
                format!(r"Firefox\{profile}\{id}"),
                label,
                &[("browser", json!("Firefox")), ("profile", json!(profile)), ("id", json!(id))],
            ));
        }
    }
}

// ---------------------------------------------------------------- Apps from the Store and other app packages
// Start-up entries and menu items are declared in the package's own manifest. The version is part of the folder name
// and changes often, so neither belongs in the details that are compared.

const MODEL: &str = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel";

/// A program can bring a small package for its Windows 11 menu items. Windows then keeps the package's own files in the
/// WindowsApps folder, while the registry names the program's folder.
pub fn package_file(dir: &str, package: &str, file: &str, store: &str) -> Option<String> {
    [format!(r"{dir}\{file}"), format!(r"{store}\{package}\{file}")].into_iter().find(|p| Path::new(p).is_file())
}

struct Package {
    version: Vec<u64>,
    dir: String,
    full: String,
    title: String,
}
pub fn packages(out: &mut Found) -> Outcome {
    let Some(root) = reg::open(&format!(r"{MODEL}\Repository\Packages")).map_err(why)? else { return Ok(()) };
    let store = format!(r"{}\WindowsApps", env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()));
    let mut newest: BTreeMap<String, Package> = BTreeMap::new();
    for (full, key) in out.keys(&root, "app") {
        let parts: Vec<&str> = full.split('_').collect();
        let dir = reg::text(&key, "PackageRootFolder");
        // Windows keeps some records of packages that are gone.
        if parts.len() != 5 || !text::is_local(&dir) || !Path::new(&dir).is_dir() {
            continue;
        }
        let version: Vec<u64> = parts[1].split('.').filter_map(|n| n.parse().ok()).collect();
        let family = format!("{}_{}", parts[0], parts[4]);
        if newest.get(&family).is_some_and(|p| p.version >= version) {
            continue;
        }
        let mut title = reg::text(&key, "DisplayName");
        // Some parts of Windows have only a number as their name, but a readable folder.
        if re!("^[0-9a-f]{8}-").is_match(parts[0]) && (title.is_empty() || title.starts_with('@')) {
            title = re!("_[^_]*$").replace(text::file_name(&dir), "").into_owned();
        }
        newest.insert(family, Package { version, dir, full: full.clone(), title });
    }
    for (family, p) in newest {
        let mut states = HashMap::new();
        if let Some(key) = reg::find(&format!(r"{MODEL}\SystemAppData\{family}")) {
            for (name, sub) in out.keys(&key, "app") {
                if let Some(state) = reg::number(&sub, "State") {
                    states.insert(name, state);
                }
            }
        }
        let (source, signer) = if text::starts_with(&p.dir, &format!("{}\\", text::windows_dir())) {
            ("Windows itself", String::new())
        } else {
            match package_file(&p.dir, &p.full, "AppxSignature.p7x", &store).and_then(|f| trust::package_signer(&f)) {
                None => ("no signature found", String::new()),
                Some((_, issuer)) if issuer.starts_with("Microsoft Marketplace ") => ("Microsoft Store", String::new()),
                Some((name, _)) => ("signed by its maker, not from the Store", name),
            }
        };
        let xml = package_file(&p.dir, &p.full, "AppxManifest.xml", &store)
            .and_then(|f| std::fs::read(f).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        if !manifest(out, &family, &p.title, source, &signer, xml.as_deref().unwrap_or("<Package/>"), &states) {
            out.skip("app");
        }
    }
    Ok(())
}

/// Names such as "ms-resource:AppName" are translated by Windows, so they say nothing here.
fn readable(text: &str) -> bool {
    !text.is_empty() && !text::starts_with(text, "ms-resource:") && !text.starts_with("@{")
}
/// Returns false if the manifest makes no sense.
pub fn manifest(out: &mut Found, family: &str, title: &str, source: &str, signer: &str, xml: &str, states: &HashMap<String, u32>) -> bool {
    let Ok(doc) = Document::parse(xml.trim_start_matches('\u{feff}')) else { return false };
    let root = doc.root_element();
    let property = |name: &'static str| {
        named(root, "Properties").flat_map(|p| named(p, name)).next().map(|n| inner(n).trim().to_string()).unwrap_or_default()
    };
    if property("Framework") == "true" || property("ResourcePackage") == "true" {
        return true;
    }
    let attribute = |n: Node, name: &str| n.attribute(name).unwrap_or("").to_string();
    let extensions = |category: &'static str| {
        doc.descendants().filter(move |n| n.tag_name().name() == "Extension" && n.attribute("Category") == Some(category))
    };

    let title = [title.to_string(), property("DisplayName")]
        .into_iter()
        .find(|t| readable(t))
        .unwrap_or_else(|| re!("_[^_]*$").replace(family, "").into_owned());
    let maker = if signer.is_empty() { property("PublisherDisplayName") } else { signer.to_string() };
    let maker = if readable(&maker) { maker } else { String::new() };
    let full = doc.descendants().any(|n| n.tag_name().name() == "Capability" && n.attribute("Name") == Some("runFullTrust"));
    let access = if full { "full, like an ordinary program" } else { "limited" };
    out.add(Item::new(
        "app",
        format!(r"app\{family}"),
        title.clone(),
        &[("package", json!(family)), ("maker", json!(maker)), ("source", json!(source)), ("access", json!(access))],
    ));

    for task in extensions("windows.startupTask").flat_map(|e| named(e, "StartupTask")) {
        let id = attribute(task, "TaskId");
        // 2 and 4 mean on. Without a recorded choice, the app's own default counts.
        let on = states.get(&id).map_or_else(|| attribute(task, "Enabled") == "true", |s| [2, 4].contains(s));
        if on {
            let label = attribute(task, "DisplayName");
            out.add(Item::new(
                "startup",
                format!(r"app\{family}\{id}"),
                if readable(&label) { label } else { title.clone() },
                &[("package", json!(family)), ("maker", json!(maker))],
            ));
        }
    }

    let mut menus: Vec<(String, Vec<String>)> = vec![];
    for verb in extensions("windows.fileExplorerContextMenus").flat_map(|e| e.descendants()).filter(|n| n.tag_name().name() == "Verb") {
        let id = attribute(verb, "Clsid").trim_matches(['{', '}']).to_lowercase();
        let kind = verb.parent().map(|p| attribute(p, "Type")).unwrap_or_default();
        let place = match kind.to_lowercase().as_str() {
            "*" => "files".to_string(),
            "directory" => "directory".into(),
            r"directory\background" => "folder background".into(),
            "drive" => "drive".into(),
            _ => format!("{kind} files"),
        };
        let at = menus.iter().position(|m| m.0 == id).unwrap_or_else(|| {
            menus.push((id, vec![]));
            menus.len() - 1
        });
        if !menus[at].1.contains(&place) {
            menus[at].1.push(place);
        }
    }
    for (id, mut places) in menus {
        if places.iter().filter(|p| p.starts_with('.')).count() > 3 {
            places.retain(|p| !p.starts_with('.'));
            places.push("some file types".into());
        }
        places.sort();
        out.add(Item::new(
            "explorer",
            format!(r"app\{family}\{id}"),
            title.clone(),
            &[
                ("package", json!(family)),
                ("maker", json!(maker)),
                ("component", json!(format!("{{{id}}}"))),
                ("where", json!(format!("{} (menu)", places.join(", ")))),
            ],
        ));
    }
    true
}
