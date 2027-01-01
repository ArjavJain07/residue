//! Fingerprints of the files that run by themselves, so that a swapped one is noticed.

use super::{Found, Step, Watcher};
use crate::areas::area;
use crate::model::Item;
use crate::text::{file_exists, files_in};
use crate::{clock, trust};
use rayon::prelude::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Places whose entries run code.
pub const RUNS_CODE: &[&str] = &["startup", "task", "service", "driver", "wmi", "hijack", "explorer"];

pub fn files_of(item: &Item) -> Vec<String> {
    ["command", "library"]
        .iter()
        .map(|n| item.text(n))
        .filter(|t| !t.is_empty() && !crate::text::starts_with(t, "component "))
        .flat_map(|t| files_in(&t))
        .collect()
}
/// The same file always gets the same name, whatever way it was written.
pub fn full_path(path: &str) -> String {
    std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.into()).to_lowercase()
}

pub fn fingerprint(path: &str, deep: bool) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    if deep {
        let mut part = vec![0u8; 1024 * 1024];
        loop {
            match file.read(&mut part)? {
                0 => break,
                n => sha.update(&part[..n]),
            }
        }
    } else {
        // Programs keep their build details at the start and their signature at the end.
        const PART: u64 = 64 * 1024;
        let size = file.metadata()?.len();
        let mut buffer = Vec::with_capacity(2 * PART as usize);
        (&mut file).take(PART).read_to_end(&mut buffer)?;
        if size > PART {
            file.seek(SeekFrom::Start(PART.max(size - PART)))?;
            file.take(PART).read_to_end(&mut buffer)?;
        }
        sha.update(&buffer);
    }
    let hash: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{}:{hash}", if deep { "full" } else { "quick" }))
}

fn describe(id: &str, users: &[String], deep: bool) -> io::Result<Item> {
    let info = std::fs::metadata(id)?;
    let mut item = Item::new(
        "file",
        id,
        crate::text::file_name(id),
        &[
            ("command", json!(id)),
            ("size", json!(info.file_size())),
            ("modified", json!(clock::exact(info.last_write_time()))),
            ("version", json!(trust::version_info(id, &["FileVersion"])[0])),
            ("maker", json!(trust::embedded_maker(id))),
            ("fingerprint", json!(fingerprint(id, deep)?)),
        ],
    );
    let mut names: Vec<String> = users.iter().take(5).cloned().collect();
    if users.len() > 5 {
        names.push(format!("and {} more", users.len() - 5));
    }
    item.uses = Some(names);
    Ok(item)
}

pub fn used_by(items: &[Item], deep: bool, watch: Watcher) -> Found {
    let mut order: Vec<String> = vec![];
    let mut uses: HashMap<String, Vec<String>> = HashMap::new();
    for item in items.iter().filter(|i| RUNS_CODE.contains(&i.area.as_str())) {
        let mut seen = vec![];
        for path in files_of(item).into_iter().filter(|p| file_exists(p)) {
            let id = full_path(&path);
            if seen.contains(&id) {
                continue;
            }
            uses.entry(id.clone()).or_insert_with(|| {
                order.push(id.clone());
                vec![]
            });
            uses.get_mut(&id).unwrap().push(format!("{} ({})", item.name, area(&item.area).label.to_lowercase()));
            seen.push(id);
        }
    }
    let (done, total) = (AtomicUsize::new(0), order.len());
    let all: Vec<io::Result<Item>> = order
        .par_iter()
        .map(|id| {
            let item = describe(id, &uses[id], deep);
            watch(Step { stage: "files", label: crate::text::file_name(id).into(), done: done.fetch_add(1, Ordering::Relaxed) + 1, total });
            item
        })
        .collect();
    let mut out = Found::default();
    for item in all {
        match item {
            Ok(i) => out.add(i),
            Err(_) => out.skip("file"),
        }
    }
    out
}
