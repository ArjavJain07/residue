//! Add-ons of File Explorer: right-click menu items, extra property pages and icon marks.

use super::system::component_file;
use super::{why, Found, Outcome};
use crate::model::Item;
use crate::{re, reg, text};
use serde_json::json;

/// One add-on is often registered for files, folders and drives. It is listed once, with all its places.
#[derive(Default)]
struct List(Vec<(Item, Vec<String>)>);
impl List {
    fn add(&mut self, id: String, place: &str, make: impl FnOnce(&str) -> Item) {
        let at = self.0.iter().position(|(i, _)| i.id.eq_ignore_ascii_case(&id)).unwrap_or_else(|| {
            self.0.push((make(&id), vec![]));
            self.0.len() - 1
        });
        let places = &mut self.0[at].1;
        if !places.iter().any(|p| p == place) {
            places.push(place.into());
        }
    }
    fn component(&mut self, hive: &str, name: &str, value: &str, place: &str) {
        let is_id = |t: &str| re!(r"^\{[0-9a-f-]{36}\}$").is_match(t);
        let clsid = if is_id(value) {
            value
        } else if is_id(name) {
            name
        } else {
            return;
        };
        let mut label = name.trim().to_string();
        if is_id(&label) {
            label = if is_id(value) { String::new() } else { value.to_string() };
            if label.is_empty() {
                label = reg::find(&format!(r"{hive}\Software\Classes\CLSID\{clsid}")).map(|k| reg::text(&k, "")).unwrap_or_default();
            }
            if label.is_empty() {
                label = clsid.to_string();
            }
        }
        self.add(format!(r"{hive}\{}", clsid.to_lowercase()), place, |id| {
            Item::new("explorer", id, label, &[("library", json!(component_file(clsid))), ("component", json!(clsid))])
        });
    }
}

pub fn add_ons(out: &mut Found) -> Outcome {
    add_ons_in(
        out,
        &[r"HKLM\Software\Classes", r"HKCU\Software\Classes"],
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\ShellIconOverlayIdentifiers",
    )
}
pub fn add_ons_in(out: &mut Found, roots: &[&str], overlays: &str) -> Outcome {
    let mut list = List::default();
    for root in roots {
        let hive = &root[..4];
        for (class, on) in [
            ("*", "files"),
            ("AllFilesystemObjects", "files and folders"),
            ("Directory", "directory"),
            (r"Directory\Background", "folder background"),
            ("Folder", "folder"),
            ("Drive", "drive"),
            ("DesktopBackground", "desktop"),
        ] {
            for (kind, word) in [
                ("ContextMenuHandlers", "context menu"),
                ("PropertySheetHandlers", "property sheet"),
                ("DragDropHandlers", "drag drop"),
                ("CopyHookHandlers", "copy hook"),
            ] {
                let Some(key) = reg::open(&format!(r"{root}\{class}\shellex\{kind}")).map_err(why)? else { continue };
                for (name, sub) in out.keys(&key, "explorer") {
                    list.component(hive, &name, &reg::text(&sub, ""), &format!("{on} ({word})"));
                }
            }
            let Some(key) = reg::open(&format!(r"{root}\{class}\shell")).map_err(why)? else { continue };
            for (name, sub) in out.keys(&key, "explorer") {
                let label = ["MUIVerb", ""]
                    .iter()
                    .map(|n| reg::text(&sub, n).replace('&', ""))
                    .find(|t| !t.is_empty() && !t.starts_with('@'))
                    .unwrap_or_else(|| name.clone());
                let command = reg::child(&sub, "command").ok().flatten().map(|k| reg::text(&k, "")).unwrap_or_default();
                let handler = reg::text(&sub, "ExplorerCommandHandler");
                let place = format!("{on} (menu)");
                if !command.is_empty() {
                    list.add(format!(r"{hive}\menu\{name}\{}", text::program_path(&command).to_lowercase()), &place, |id| {
                        Item::new("explorer", id, label, &[("command", json!(command))])
                    });
                } else if !handler.is_empty() {
                    list.component(hive, &label, &handler, &place);
                }
            }
        }
    }
    if let Some(key) = reg::open(overlays).map_err(why)? {
        for (name, sub) in out.keys(&key, "explorer") {
            list.component(&overlays[..4], &name, &reg::text(&sub, ""), "icon marks");
        }
    }
    for (mut item, mut places) in list.0 {
        places.sort();
        item.detail.insert("where".into(), json!(places.join(", ")));
        out.add(item);
    }
    Ok(())
}
