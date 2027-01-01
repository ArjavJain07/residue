//! Reads the places where programs leave things. Nothing here changes anything.

pub mod apps;
pub mod explorer;
pub mod files;
pub mod network;
pub mod system;

use crate::areas::area;
use crate::model::{Item, Snapshot, SNAPSHOT_FORMAT};
use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use winreg::RegKey;

/// Missing administrator rights are normal, so that case must not sound like a fault.
pub const NEEDS_ADMIN: &str = "needs administrator rights";

/// What one reader found. Entries that Windows protects are counted, so one of them can't hide the rest.
#[derive(Default)]
pub struct Found {
    pub items: Vec<Item>,
    pub skipped: BTreeMap<String, u64>,
}
impl Found {
    pub fn add(&mut self, item: Item) {
        self.items.push(item);
    }
    pub fn skip(&mut self, area: &str) {
        *self.skipped.entry(area.into()).or_default() += 1;
    }
    /// Every subkey that may be read.
    pub fn keys(&mut self, root: &RegKey, area: &str) -> Vec<(String, RegKey)> {
        let mut out = vec![];
        for name in crate::reg::names(root) {
            match crate::reg::child(root, &name) {
                Ok(Some(key)) => out.push((name, key)),
                Ok(None) => {}
                Err(_) => self.skip(area),
            }
        }
        out
    }
}

pub type Outcome = Result<(), String>;
pub(crate) fn why(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied {
        NEEDS_ADMIN.into()
    } else {
        e.to_string()
    }
}

type Reader = (&'static str, fn(&mut Found) -> Outcome);
const READERS: &[Reader] = &[
    ("startup", system::startup),
    ("task", system::tasks),
    ("service", system::services),
    ("wmi", system::wmi_triggers),
    ("hijack", system::hijacks),
    ("defender", system::defender),
    ("cert", system::certificates),
    ("hosts", network::hosts),
    ("proxy", network::proxy),
    ("dns", network::dns),
    ("extension", apps::extensions),
    ("explorer", explorer::add_ons),
    ("firewall", network::firewall),
    ("path", system::path),
    ("program", apps::programs),
    ("app", apps::packages),
];

/// What is happening right now, for whoever shows it.
#[derive(Clone, Debug)]
pub struct Step {
    pub stage: &'static str,
    pub label: String,
    pub done: usize,
    pub total: usize,
}
pub type Watcher<'a> = &'a (dyn Fn(Step) + Sync);
pub fn quiet(_: Step) {}

pub fn is_admin() -> bool {
    // SAFETY: takes nothing and only answers yes or no.
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool()
}

/// Reads everything. `deep` fingerprints whole files instead of their beginning and end.
pub fn snapshot(deep: bool, watch: Watcher) -> Snapshot {
    let finished = AtomicUsize::new(0);
    // The places do not depend on each other, so they are read at the same time.
    let results: Vec<(&str, Found, Outcome)> = std::thread::scope(|scope| {
        let running: Vec<_> = READERS
            .iter()
            .map(|&(name, read)| {
                let finished = &finished;
                scope.spawn(move || {
                    let _com = Com::start();
                    let mut found = Found::default();
                    let outcome = read(&mut found);
                    let done = finished.fetch_add(1, Ordering::Relaxed) + 1;
                    watch(Step { stage: "read", label: area(name).label.into(), done, total: READERS.len() });
                    (name, found, outcome)
                })
            })
            .collect();
        running
            .into_iter()
            .zip(READERS)
            .map(|(r, (name, _))| r.join().unwrap_or_else(|_| (name, Found::default(), Err("something unexpected happened".into()))))
            .collect()
    });

    let (mut items, mut unread, mut skipped) = (vec![], BTreeMap::new(), BTreeMap::new());
    let mut count = |more: BTreeMap<String, u64>| {
        for (k, n) in more {
            *skipped.entry(k).or_insert(0) += n;
        }
    };
    for (name, found, outcome) in results {
        // An area counts only if all of it could be read, so a failure never looks like a removal.
        match outcome {
            Ok(()) => {
                items.extend(found.items);
                count(found.skipped);
            }
            Err(e) => {
                unread.insert(name.to_string(), e);
            }
        }
    }
    let files = files::used_by(&items, deep, watch);
    items.extend(files.items);
    count(files.skipped);
    Snapshot {
        format: SNAPSHOT_FORMAT.into(),
        taken: crate::clock::stamp(),
        admin: is_admin(),
        areas: Some(READERS.iter().map(|r| r.0).chain(["driver", "file"]).map(String::from).collect()),
        unread,
        skipped,
        items,
        installer: None,
    }
}

/// Some parts of Windows are reached through COM, which has to be switched on for each thread.
pub struct Com(bool);
impl Com {
    pub fn start() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        // SAFETY: matched by CoUninitialize in `drop`, on the same thread.
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: only after a successful start on this thread.
            unsafe { windows::Win32::System::Com::CoUninitialize() }
        }
    }
}
