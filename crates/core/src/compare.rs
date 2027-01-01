//! What is different between two snapshots?

use crate::areas::AREAS;
use crate::model::{Change, Field, Item, Kind, Snapshot};
use std::collections::{BTreeMap, BTreeSet};

/// Areas a snapshot says nothing about, with the reason.
pub fn not_read(s: &Snapshot) -> Vec<(String, String)> {
    let mut out: Vec<_> = s.unread.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    for a in AREAS {
        let known = match &s.areas {
            Some(list) => list.iter().any(|k| k == a.key),
            // Version 0.4 and older kept no list, and could not read these two.
            None => a.key != "explorer" && a.key != "app",
        };
        if !known {
            out.push((a.key.into(), "this snapshot was made by an older version of Residue".into()));
        }
    }
    out
}
/// The same, as names only, including places that are read together with another one.
pub fn missing(snapshots: &[&Snapshot]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = snapshots.iter().flat_map(|s| not_read(s)).map(|p| p.0).collect();
    if out.contains("service") {
        out.insert("driver".into());
    }
    out
}
/// Start-up entries and menu items of app packages are read together with the packages.
pub fn covered(missing: &BTreeSet<String>, item: &Item) -> bool {
    !missing.contains(&item.area) && !(missing.contains("app") && item.id.starts_with(r"app\"))
}

pub fn field_changes(a: &Item, b: &Item) -> Vec<Field> {
    let (x, y) = (a.fields(), b.fields());
    let names: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
    names
        .into_iter()
        .map(|n| Field { field: n.clone(), before: x.get(n).cloned().unwrap_or_default(), after: y.get(n).cloned().unwrap_or_default() })
        .filter(|f| f.before != f.after)
        .collect()
}

/// Did the contents change? Fingerprints of different kinds can't be compared, so size and date decide then.
fn replaced(a: &Item, b: &Item) -> bool {
    let (x, y) = (a.text("fingerprint"), b.text("fingerprint"));
    let kind = |t: &str| t.split(':').next().unwrap_or("").to_string();
    let same_kind = kind(&x) == kind(&y);
    if same_kind && kind(&x) == "full" {
        return x != y;
    }
    (same_kind && x != y) || a.text("size") != b.text("size") || a.text("modified") != b.text("modified")
}

pub fn compare(before: &Snapshot, after: &Snapshot) -> Vec<Change> {
    let missing = missing(&[before, after]);
    let index = |s: &'_ Snapshot| -> BTreeMap<String, Item> {
        // Case does not matter to Windows, and PATH entries can be listed twice.
        s.items.iter().filter(|i| covered(&missing, i)).map(|i| (i.key().to_lowercase(), i.clone())).collect()
    };
    let (old, new) = (index(before), index(after));
    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut out = vec![];
    for k in keys {
        match (old.get(k), new.get(k)) {
            (Some(a), Some(b)) => {
                // A file matters only when it was swapped.
                if b.area == "file" && !replaced(a, b) {
                    continue;
                }
                let fields = field_changes(a, b);
                if !fields.is_empty() {
                    out.push(Change { kind: Kind::Changed, item: b.clone(), fields });
                }
            }
            // The entry that runs a file is reported by itself.
            (a, b) => {
                let (kind, item) = if let Some(b) = b { (Kind::Added, b) } else { (Kind::Removed, a.unwrap()) };
                if item.area != "file" {
                    out.push(Change { kind, item: item.clone(), fields: vec![] });
                }
            }
        }
    }
    out
}
