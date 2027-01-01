//! What a snapshot and a result look like. Snapshots keep the format of the PowerShell version, so old ones still work.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub type Detail = Map<String, Value>;
pub type Fields = BTreeMap<String, String>;

pub const SNAPSHOT_FORMAT: &str = "residue-snapshot-1";
pub const RESULT_FORMAT: &str = "residue-result-1";

fn text_or_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

/// One thing Residue knows how to read: a startup entry, a service, a certificate and so on.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Item {
    pub area: String,
    pub id: String,
    #[serde(default, deserialize_with = "text_or_empty")]
    pub name: String,
    #[serde(default)]
    pub detail: Detail,
    /// Where a program is installed. Kept outside `detail`, because it is not compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Which entries use this file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<Vec<String>>,
}

impl Item {
    pub fn new(area: &str, id: impl Into<String>, name: impl Into<String>, detail: &[(&str, Value)]) -> Self {
        Item {
            area: area.into(),
            id: id.into(),
            name: name.into(),
            detail: detail.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
            folder: None,
            uses: None,
        }
    }
    pub fn key(&self) -> String {
        format!("{}|{}", self.area, self.id)
    }
    pub fn fields(&self) -> Fields {
        fields(&self.detail)
    }
    pub fn text(&self, name: &str) -> String {
        self.detail.get(name).map(as_text).unwrap_or_default()
    }
}

/// Values are compared as text. "True" and "False" are spelled the way older snapshots were compared.
pub fn as_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(as_text).collect::<Vec<_>>().join(" "),
        other => other.to_string(),
    }
}
pub fn fields(detail: &Detail) -> Fields {
    detail.iter().map(|(k, v)| (k.clone(), as_text(v))).collect()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Installer {
    #[serde(deserialize_with = "text_or_empty")]
    pub file: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub product: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub company: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub signer: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub format: String,
    pub taken: String,
    pub admin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub areas: Option<Vec<String>>,
    #[serde(default)]
    pub unread: BTreeMap<String, String>,
    #[serde(default)]
    pub skipped: BTreeMap<String, u64>,
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installer: Option<Installer>,
}

impl Snapshot {
    /// Whole files were fingerprinted, so the next snapshot has to do the same.
    pub fn is_deep(&self) -> bool {
        self.items.iter().any(|i| i.area == "file" && i.text("fingerprint").starts_with("full:"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Added,
    Changed,
    Removed,
    Present,
    List,
}
impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Added => "added",
            Kind::Changed => "changed",
            Kind::Removed => "removed",
            Kind::Present => "present",
            Kind::List => "list",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    High,
    Notice,
    Info,
}
impl Level {
    pub const ALL: [Level; 3] = [Level::High, Level::Notice, Level::Info];
    pub fn key(self) -> &'static str {
        match self {
            Level::High => "high",
            Level::Notice => "notice",
            Level::Info => "info",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Level::High => "Look closely",
            Level::Notice => "Worth knowing",
            Level::Info => "Usually harmless",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Field {
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct Change {
    pub kind: Kind,
    pub item: Item,
    pub fields: Vec<Field>,
}
impl Change {
    pub fn present(item: &Item) -> Self {
        Change { kind: Kind::Present, item: item.clone(), fields: vec![] }
    }
}

/// One explained entry in a result.
#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub level: Level,
    pub link: String,
    pub change: Kind,
    pub status: String,
    pub note: String,
    pub area: String,
    pub label: String,
    pub name: String,
    pub id: String,
    pub publisher: String,
    pub known: String,
    pub detail: Detail,
    pub fields: Vec<Field>,
    pub uses: Vec<String>,
    pub clues: Vec<String>,
    pub what: String,
    pub why: String,
    pub undo: String,
    pub attack: String,
    pub mark: String,
    pub familiar: bool,
    /// How many of the clues are common in honest programs, too.
    #[serde(skip)]
    pub mild: usize,
}
impl Finding {
    pub fn text(&self, name: &str) -> String {
        self.detail.get(name).map(as_text).unwrap_or_default()
    }
    pub fn key(&self) -> String {
        format!("{}|{}", self.area, self.id)
    }
    pub fn entries(&self) -> Vec<String> {
        self.detail.get("entries").and_then(Value::as_array).map(|a| a.iter().map(as_text).collect()).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Changes,
    Leftovers,
    Check,
}
