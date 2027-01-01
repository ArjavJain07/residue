//! Where Residue keeps its snapshots: one folder on this PC, in plain JSON.

use crate::model::{Finding, Snapshot, SNAPSHOT_FORMAT};
use crate::text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub type Fallible<T> = Result<T, String>;

pub struct Store {
    pub folder: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub key: String,
    pub mark: String,
    pub name: String,
    pub since: String,
}
pub type Marks = BTreeMap<String, Mark>;
#[derive(Serialize, Deserialize)]
struct MarkFile {
    format: String,
    items: Vec<Mark>,
}
const MARK_FORMAT: &str = "residue-known-1";
pub fn mark_key(f: &Finding) -> String {
    f.key()
}

/// A watched install that can be looked at again.
#[derive(Clone, Debug, Serialize)]
pub struct Install {
    pub name: String,
    pub title: String,
    pub date: String,
    /// The "after" snapshot is missing, so the comparison still has to be made.
    pub unfinished: bool,
}

impl Store {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Store { folder: folder.into() }
    }
    /// The usual place, which belongs to the signed-in person and survives updates of Residue.
    pub fn usual() -> Self {
        // Not "Residue": the setup puts the program there, and uninstalling must not touch what people saved.
        Store::new(env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("Residue Snapshots"))
    }
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
    pub fn part(&self, install: &str, part: &str) -> PathBuf {
        self.file(&format!("{install}-{part}.json"))
    }

    /// Writes to a second file first, so a crash or a full disk never destroys what was there.
    pub fn save(&self, path: &Path, text: &str) -> Fallible<()> {
        let fail = |e: io::Error| format!("Could not save {}: {e}", path.display());
        fs::create_dir_all(path.parent().unwrap_or(&self.folder)).map_err(fail)?;
        let draft = path.with_extension("tmp");
        fs::write(&draft, text).and_then(|_| fs::rename(&draft, path)).map_err(fail)
    }
    pub fn save_snapshot(&self, path: &Path, s: &Snapshot) -> Fallible<()> {
        self.save(path, &serde_json::to_string(s).map_err(|e| e.to_string())?)
    }

    pub fn last_check(&self) -> PathBuf {
        self.file("last-check.json")
    }

    pub fn marks(&self) -> Fallible<Marks> {
        let file = self.file("known.json");
        if !file.exists() {
            return Ok(Marks::new());
        }
        read_text(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<MarkFile>(&t).ok())
            .filter(|m| m.format == MARK_FORMAT)
            .map(|m| m.items.into_iter().map(|i| (i.key.clone(), i)).collect())
            .ok_or_else(|| {
                format!("The list of things you marked as known could not be read: {}. Delete it to start a new one.", file.display())
            })
    }
    pub fn save_marks(&self, marks: &Marks) -> Fallible<()> {
        let text = serde_json::to_string_pretty(&MarkFile { format: MARK_FORMAT.into(), items: marks.values().cloned().collect() })
            .map_err(|e| e.to_string())?;
        self.save(&self.file("known.json"), &text)
    }
    pub fn set_known(&self, f: &Finding, known: bool) -> Fallible<()> {
        let mut marks = self.marks()?;
        let key = mark_key(f);
        if known {
            marks.insert(key.clone(), Mark { key, mark: f.mark.clone(), name: f.name.clone(), since: crate::clock::today() });
        } else {
            marks.remove(&key);
        }
        self.save_marks(&marks)
    }

    /// Watched installs, newest first.
    pub fn installs(&self) -> Vec<Install> {
        let mut found = vec![];
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix("-before.json") else { continue };
            let time = entry.metadata().and_then(|m| m.modified()).ok();
            found.push((time, self.install(name, &entry.path())));
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found.into_iter().map(|f| f.1).collect()
    }
    fn install(&self, name: &str, before: &Path) -> Install {
        /// Only the two small parts that are needed. The long list of entries is skipped.
        #[derive(Deserialize)]
        struct Head {
            #[serde(default)]
            taken: String,
            installer: Option<crate::model::Installer>,
        }
        let head = read_text(before).ok().and_then(|t| serde_json::from_str::<Head>(&t).ok());
        let plain = without_date(name);
        let title = head
            .as_ref()
            .and_then(|h| h.installer.as_ref())
            .map(|i| if i.product.is_empty() { i.file.clone() } else { i.product.clone() })
            .filter(|t| !t.is_empty());
        Install {
            name: name.into(),
            title: title.unwrap_or(plain),
            date: head.map(|h| h.taken).unwrap_or_default(),
            unfinished: !self.part(name, "after").exists(),
        }
    }
    /// Removes the saved snapshots of one install. They hold nothing but Residue's own notes.
    pub fn forget_install(&self, name: &str) -> Fallible<()> {
        if !is_plain_name(name) {
            return Err("That is not the name of a saved install.".into());
        }
        for end in ["before.json", "after.json", "report.html", "leftovers.html", "share.txt", "leftovers-share.txt"] {
            match fs::remove_file(self.file(&format!("{name}-{end}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("Could not delete it: {e}")),
                _ => {}
            }
        }
        Ok(())
    }
    /// Copies snapshots from another folder, such as one used by an older version. Nothing here is overwritten.
    pub fn bring_in(&self, from: &Path) -> Fallible<usize> {
        fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        // People may choose the program's folder or the "snapshots" folder in it.
        let inner = from.join("snapshots");
        let from = if inner.is_dir() { inner.as_path() } else { from };
        let mut count = 0;
        for path in fs::read_dir(from).map_err(|e| e.to_string())?.flatten().map(|e| e.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let ours = name == "known.json" || name == "last-check.json" || name.ends_with("-before.json") || name.ends_with("-after.json");
            let target = self.file(&name);
            if ours && !target.exists() {
                fs::copy(&path, target).map_err(|e| e.to_string())?;
                count += usize::from(name.ends_with("-before.json"));
            }
        }
        Ok(count)
    }
}

/// Names become part of file names, so nothing in them may lead to another folder.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c)) && !name.contains("..")
}
fn read_text(path: &Path) -> io::Result<String> {
    fs::read_to_string(path).map(|t| t.trim_start_matches('\u{feff}').to_string())
}
pub fn load(path: &Path) -> Fallible<Snapshot> {
    if !path.is_file() {
        return Err(format!("There is no snapshot at {}", path.display()));
    }
    read_text(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Snapshot>(&t).ok())
        .filter(|s| s.format == SNAPSHOT_FORMAT)
        .ok_or_else(|| format!("{} is not a Residue snapshot", path.display()))
}

/// Installs of the same file differ only in their date.
pub fn without_date(name: &str) -> String {
    crate::re!(r"-\d{8}-\d{6}$").replace(name, "").into_owned()
}

/// A new name every time, so an earlier result is never overwritten.
pub fn new_name(installer: &str) -> String {
    let stem = crate::re!(r"\.[^.]*$").replace(text::file_name(installer), "").into_owned();
    let base: String = crate::re!("[^A-Za-z0-9_-]+").replace_all(&stem, "-").chars().take(24).collect();
    format!("{base}-{}", crate::clock::compact())
}
