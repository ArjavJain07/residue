//! The three questions Residue answers: what changed, what was left behind, and what is on this PC.

use crate::areas::{area, leftover_undo, order, AREAS};
use crate::compare::{compare, covered, missing, not_read};
use crate::explain::{is_usual, program_of, Evidence, Explainer};
use crate::model::*;
use crate::re;
use crate::read::files::{files_of, full_path};
use crate::read::{Step, Watcher, NEEDS_ADMIN};
use crate::store::{mark_key, Marks};
use crate::text::{file_exists, is_local};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Outcome {
    pub format: &'static str,
    pub mode: Mode,
    pub before: String,
    pub after: String,
    pub program: String,
    pub warnings: Vec<String>,
    pub findings: Vec<Finding>,
}

fn sort(findings: &mut [Finding]) {
    findings.sort_by_cached_key(|f| (f.level, order(&f.area), f.name.to_lowercase()));
}
fn unique(list: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    list.into_iter().filter(|w| seen.insert(w.clone())).collect()
}

pub fn unread_text(place: &str, why: &str) -> String {
    let label = area(place).label;
    if why == NEEDS_ADMIN {
        format!("Skipped: {label}. This is normal: Windows shows it only to administrators.")
    } else {
        format!("Could not read: {label} ({}).", why.trim_end_matches('.'))
    }
}
/// What could make the comparison incomplete or misleading.
fn warnings(snapshots: &[&Snapshot]) -> Vec<String> {
    let mut out = vec![];
    if snapshots.iter().any(|s| s.admin) && snapshots.iter().any(|s| !s.admin) {
        out.push("One snapshot was taken as administrator and the other was not. An administrator can see more, so some differences may not be real. Take both the same way.".into());
    }
    for s in snapshots {
        out.extend(not_read(s).iter().map(|(place, why)| unread_text(place, why)));
        for place in s.skipped.keys() {
            let normal = if s.admin { "" } else { " This is normal: Windows shows some of them only to administrators." };
            out.push(format!("Some details could not be read: {}.{normal}", area(place).label));
        }
    }
    out
}

fn prepare(ex: &Explainer, items: &mut dyn Iterator<Item = &Item>, watch: Watcher) {
    let programs: Vec<String> = items.map(program_of).collect();
    ex.signers.prepare(programs, |done, total| watch(Step { stage: "signatures", label: "Who made each program".into(), done, total }));
}

pub fn changes(ex: &Explainer, before: &Snapshot, after: &Snapshot, watch: Watcher) -> Outcome {
    let found = compare(before, after);
    prepare(ex, &mut found.iter().map(|c| &c.item), watch);
    let evidence = Evidence::gather(&found, after.installer.as_ref());
    let mut findings: Vec<Finding> = found.iter().map(|c| ex.explain(c, Some(&evidence))).collect();
    sort(&mut findings);
    Outcome {
        format: RESULT_FORMAT,
        mode: Mode::Changes,
        before: before.taken.clone(),
        after: after.taken.clone(),
        program: evidence.title,
        warnings: unique(warnings(&[before, after])),
        findings,
    }
}

// ---------------------------------------------------------------- Leftovers

fn count_files(dir: &Path, limit: usize) -> usize {
    let (mut count, mut queue) = (0, vec![dir.to_path_buf()]);
    while let Some(d) = queue.pop() {
        for entry in std::fs::read_dir(d).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(t) if t.is_dir() => queue.push(entry.path()),
                _ => count += 1,
            }
            if count >= limit {
                return limit;
            }
        }
    }
    count
}

/// What an install changed that is still so now. "after" is the snapshot from just after the install.
pub fn leftovers(ex: &Explainer, before: &Snapshot, after: &Snapshot, now: &Snapshot, watch: Watcher) -> Outcome {
    let during = compare(before, after);
    let evidence = Evidence::gather(&during, after.installer.as_ref());
    let first: HashMap<String, &Change> = during.iter().map(|c| (c.item.key().to_lowercase(), c)).collect();
    // The files may be gone, but the snapshot remembers who signed them.
    let makers: HashMap<&str, String> = after.items.iter().filter(|i| i.area == "file").map(|i| (i.id.as_str(), i.text("maker"))).collect();
    let unseen = missing(&[after]);
    let still = compare(before, now);
    prepare(ex, &mut still.iter().map(|c| &c.item), watch);

    let mut findings = vec![];
    for mut c in still {
        let was = first.get(&c.item.key().to_lowercase());
        if let Some(was) = was {
            // Something the install changed and the uninstaller then removed is not a leftover.
            if was.kind != c.kind {
                continue;
            }
            if c.kind == Kind::Changed {
                c.fields.retain(|f| was.fields.iter().any(|w| w.field == f.field));
                if c.fields.is_empty() {
                    continue;
                }
            }
        } else if c.kind != Kind::Added || !covered(&unseen, &c.item) {
            continue;
        }
        let mut f = ex.explain(&c, Some(&evidence));
        let path = program_of(&c.item);
        if f.link.is_empty() {
            if let Some(maker) = makers.get(path.to_lowercase().as_str()).filter(|m| !m.is_empty()) {
                f.link = evidence.link(&c.item, maker);
            }
        }
        // Programs often add more on first use. Without a link, a later change says nothing about this program.
        if was.is_none() && f.link.is_empty() {
            continue;
        }
        f.status = match (was, c.kind) {
            (None, _) => "appeared after the install",
            (_, Kind::Changed) => "still changed",
            (_, Kind::Removed) => "not put back",
            _ => "still there",
        }
        .into();
        if c.kind == Kind::Added && is_local(&path) && !file_exists(&path) {
            f.note = "The file it points to seems to be gone, so this entry probably does nothing now.".into();
        }
        if let Some(undo) = leftover_undo(&f.area) {
            f.undo = undo.into();
        }
        findings.push(f);
    }
    for (path, name) in evidence.folders.iter().filter(|f| Path::new(&f.0).is_dir()) {
        let files = count_files(Path::new(path), 1000);
        let mut f = list("folder", "Program folder", "still there", vec![]);
        f.change = Kind::Added;
        f.link = format!("This is where {name} was installed.");
        f.name = path.clone();
        f.id = path.clone();
        f.detail =
            [("files".to_string(), json!(if files == 1000 { "1000 or more".into() } else { files.to_string() }))].into_iter().collect();
        f.what = "The program was installed in this folder, and the folder is still here.".into();
        f.why = "Uninstallers often keep settings, logs or files you saved there.".into();
        f.undo = "Restart first. Then look inside for anything you want to keep before you delete it.".into();
        findings.push(f);
    }
    sort(&mut findings);

    let mut notes = vec![];
    let here: Vec<&str> =
        now.items.iter().filter(|i| i.area == "program" && evidence.programs.contains(&i.id)).map(|i| i.name.as_str()).collect();
    if !here.is_empty() {
        notes.push(format!(
            "Still installed: {}. Uninstall it first, or this list shows a working program instead of leftovers.",
            here.join(", ")
        ));
    } else if evidence.programs.is_empty() {
        notes.push(
            "The install added nothing to the list of installed apps, so Residue cannot tell whether the program is uninstalled.".into(),
        );
    }
    notes.extend(warnings(&[before, after, now]));
    Outcome {
        format: RESULT_FORMAT,
        mode: Mode::Leftovers,
        before: before.taken.clone(),
        after: now.taken.clone(),
        program: evidence.title,
        warnings: unique(notes),
        findings,
    }
}

// ---------------------------------------------------------------- Checking the PC as it is
// Everything on a normal PC is unusual to somebody, so the bar is higher here than for a change that was just made.

const PRESENT: &str = "on this PC";
const SINCE: &str = "since the last check";

fn check_level(f: &Finding, item: &Item) -> Level {
    if f.change == Kind::Removed {
        return Level::Info;
    }
    if matches!(f.area.as_str(), "wmi" | "hijack" | "cert") {
        return if is_usual(item) { Level::Info } else { Level::High };
    }
    if f.area == "defender" && f.id == "realtime" {
        return Level::High;
    }
    if f.clues.len() > f.mild || f.mild >= 2 {
        return Level::High;
    }
    // Updaters of well-known programs often hide their task. The signature was already checked against the name.
    if f.mild == 1 && !f.known.is_empty() && f.clues[0].starts_with("The task is marked as hidden") {
        return Level::Info;
    }
    if f.mild == 1 || matches!(f.area.as_str(), "hosts" | "proxy" | "defender") {
        return Level::Notice;
    }
    Level::Info
}

/// One line that stands for many entries. The names are inside.
fn list(key: &str, label: &str, status: &str, entries: Vec<String>) -> Finding {
    let about = area(key);
    Finding {
        level: Level::Info,
        link: String::new(),
        change: Kind::List,
        status: status.into(),
        note: String::new(),
        area: key.into(),
        label: label.into(),
        name: format!("{} {}", entries.len(), if entries.len() == 1 { "entry" } else { "entries" }),
        id: format!("list {label}"),
        publisher: String::new(),
        known: String::new(),
        detail: [("entries".to_string(), json!(entries))].into_iter().collect(),
        fields: vec![],
        uses: vec![],
        clues: vec![],
        mild: 0,
        what: about.what.into(),
        why: about.why.into(),
        undo: about.undo.into(),
        attack: String::new(),
        mark: String::new(),
        familiar: false,
    }
}
fn list_line(f: &Finding) -> String {
    let mut line = f.name.clone();
    if !f.known.is_empty() {
        line += &format!(": {}", f.known);
    }
    let maker = if f.publisher.is_empty() && f.area == "app" { f.text("maker") } else { f.publisher.clone() };
    if !maker.is_empty() {
        line += &format!(" ({maker})");
    }
    line
}
fn sorted(mut lines: Vec<String>) -> Vec<String> {
    lines.sort_by_cached_key(|l| l.to_lowercase());
    lines
}

/// Covers the details and the maker of an entry, so that a changed one shows up again.
/// Without a maker's signature, the contents of the file have to stay the same, too.
fn mark(f: &Finding, prints: &HashMap<&str, String>) -> String {
    let mut parts = vec![mark_key(f)];
    parts.extend(fields(&f.detail).iter().map(|(k, v)| format!("{k}={v}")));
    parts.push(format!("maker={}", f.publisher));
    if f.publisher.is_empty() {
        let item = Item { area: f.area.clone(), id: f.id.clone(), name: f.name.clone(), detail: f.detail.clone(), ..Default::default() };
        let files: BTreeSet<String> = files_of(&item)
            .iter()
            .filter(|p| is_local(p))
            .map(|p| full_path(p))
            .map(|id| format!("{id}={}", prints.get(id.as_str()).map_or("", |p| p)))
            .collect();
        parts.extend(files);
    }
    Sha256::digest(parts.join("\n")).iter().map(|b| format!("{b:02X}")).collect()
}

pub fn check(ex: &Explainer, now: &Snapshot, last: Option<&Snapshot>, marks: &Marks, watch: Watcher) -> Outcome {
    let changes = last.map(|l| compare(l, now)).unwrap_or_default();
    let standing = || now.items.iter().filter(|i| i.area != "file");
    prepare(ex, &mut standing().chain(changes.iter().map(|c| &c.item)), watch);

    let (mut findings, mut windows, mut updated, mut seen) = (vec![], vec![], vec![], HashSet::new());
    for c in &changes {
        seen.insert(c.item.key().to_lowercase());
        let mut f = ex.explain(c, None);
        f.level = check_level(&f, &c.item);
        let word = match c.kind {
            Kind::Added => "new",
            Kind::Removed => "gone",
            _ => "changed",
        };
        f.status = format!("{word} {SINCE}");
        // Updates change a lot. Verified ones without any warning sign are counted, not listed one by one.
        if f.level == Level::Info && c.kind != Kind::Removed {
            let by_windows = re!("^Microsoft Windows( Publisher)?$").is_match(&f.publisher);
            if by_windows || is_usual(&c.item) || ex.is_windows_task(&c.item) || (f.area == "app" && f.text("source") == "Windows itself") {
                windows.push(list_line(&f));
                continue;
            }
            if f.area == "file" && !f.publisher.is_empty() {
                updated.push(list_line(&f));
                continue;
            }
        }
        findings.push(f);
    }

    let mut rest: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let (mut roots, mut odd_roots) = (HashSet::new(), vec![]);
    for i in standing().filter(|i| !seen.contains(&i.key().to_lowercase())) {
        // Windows shows each certificate of the PC again for the user.
        if i.area == "cert" && !roots.insert(i.text("thumbprint")) {
            continue;
        }
        let mut f = ex.explain(&Change::present(i), None);
        f.level = check_level(&f, i);
        f.status = PRESENT.into();
        if i.area == "cert" && f.level == Level::High {
            odd_roots.push(f);
        } else if f.level != Level::Info {
            findings.push(f);
        } else {
            rest.entry(order(&i.area)).or_default().push(list_line(&f));
        }
    }
    // A company can add many certificates at once. One line for all of them keeps the other findings visible.
    if odd_roots.len() > 10 {
        let mut many = list("cert", area("cert").label, PRESENT, sorted(odd_roots.into_iter().map(|f| f.name).collect()));
        many.level = Level::High;
        many.clues = vec!["Microsoft's list of trusted certificates does not include these.".into()];
        findings.push(many);
    } else {
        for mut f in odd_roots {
            f.clues = vec!["Microsoft's list of trusted certificates does not include it.".into()];
            findings.push(f);
        }
    }

    let prints: HashMap<&str, String> =
        now.items.iter().filter(|i| i.area == "file").map(|i| (i.id.as_str(), i.text("fingerprint"))).collect();
    for f in findings.iter_mut().filter(|f| f.level != Level::Info && !matches!(f.change, Kind::List | Kind::Removed)) {
        f.mark = mark(f, &prints);
        if let Some(m) = marks.get(&mark_key(f)) {
            if m.mark == f.mark {
                f.familiar = true;
            } else {
                f.note = "You marked this as known, but it has changed since then.".into();
            }
        }
    }
    sort(&mut findings);

    let mut group = |label: &str, lines: Vec<String>, what: &str, why: &str| {
        if !lines.is_empty() {
            let mut f = list("file", label, SINCE, sorted(unique(lines)));
            f.what = what.into();
            f.why = why.into();
            f.undo = "There is usually nothing to do.".into();
            findings.push(f);
        }
    };
    group(
        "Updated programs",
        updated,
        "These files have new contents and a valid signature from their maker.",
        "Programs that update themselves do this all the time.",
    );
    group(
        "Changes to Windows itself",
        windows,
        "These parts of Windows are new or different, and Microsoft signed them.",
        "Windows updates cause this.",
    );
    for (at, lines) in rest {
        let key = AREAS.get(at).map_or("", |a| a.key);
        findings.push(list(key, area(key).label, PRESENT, sorted(lines)));
    }
    let both: Vec<&Snapshot> = last.into_iter().chain([now]).collect();
    Outcome {
        format: RESULT_FORMAT,
        mode: Mode::Check,
        before: last.map(|l| l.taken.clone()).unwrap_or_default(),
        after: now.taken.clone(),
        program: String::new(),
        warnings: unique(warnings(&both)),
        findings,
    }
}

// ---------------------------------------------------------------- The groups people see

#[derive(serde::Serialize, Clone)]
pub struct Group {
    pub key: &'static str,
    pub title: &'static str,
    pub about: String,
    /// Positions in the list of findings.
    pub findings: Vec<usize>,
}
impl Outcome {
    fn pick(&self, want: impl Fn(&Finding) -> bool) -> Vec<usize> {
        self.findings.iter().enumerate().filter(|(_, f)| want(f)).map(|(i, _)| i).collect()
    }
    pub fn groups(&self) -> Vec<Group> {
        let mut out = vec![];
        let mut add = |key, title, about: &str, findings: Vec<usize>| {
            if !findings.is_empty() {
                out.push(Group { key, title, about: about.into(), findings });
            }
        };
        if self.mode == Mode::Check {
            let fresh = |f: &Finding| f.status.ends_with(SINCE);
            add("high", Level::High.title(), "", self.pick(|f| !f.familiar && f.level == Level::High));
            add("new", "Since the last check", "", self.pick(|f| !f.familiar && f.level != Level::High && fresh(f)));
            add(
                "notice",
                Level::Notice.title(),
                "Many honest programs look like this, too. Check that you recognise the names.",
                self.pick(|f| !f.familiar && f.level == Level::Notice && !fresh(f)),
            );
            add("known", "You know these", "You marked these as known. If the details or the maker change, or the contents of an unsigned file, Residue points them out again.", self.pick(|f| f.familiar));
            add(
                "other",
                "Everything else",
                "Residue noticed nothing unusual here. That doesn't make all of it harmless. Open a line to see the names.",
                self.pick(|f| !f.familiar && f.level == Level::Info && !fresh(f)),
            );
            return out;
        }
        // Anything to look at closely stays on top, linked or not. So do new drivers: many programs bring one made by
        // somebody else, and drivers control the whole PC.
        let stays = |f: &Finding| {
            f.level == Level::High || (f.area == "driver" && f.change == Kind::Added) || self.program.is_empty() || !f.link.is_empty()
        };
        for level in Level::ALL {
            add(level.key(), level.title(), "", self.pick(|f| f.level == level && stays(f)));
        }
        let about = format!("Nothing here clearly points to {}. Windows, another program or an automatic update may have made these changes. A program can also use a different name, so give the list a quick look.", self.program);
        add("other", "Changed at the same time", &about, self.pick(|f| !stays(f)));
        out
    }

    pub fn heading(&self) -> String {
        let program = if self.program.is_empty() { "the install" } else { &self.program };
        match self.mode {
            Mode::Check => "What's on this PC".into(),
            Mode::Leftovers => format!("What {program} left behind"),
            Mode::Changes if self.program.is_empty() => "What changed on this PC".into(),
            Mode::Changes => format!("What changed with {program}"),
        }
    }
    pub fn intro(&self) -> String {
        match self.mode {
            Mode::Changes => "Residue shows changes. It can't tell whether something is malware, and Windows or other programs may have made some of these changes at the same time. If you don't recognise something, look up its name before you act.".into(),
            Mode::Leftovers => "These changes were made during or after the install and are still here. If you have not restarted since uninstalling, do that and check again. Leftovers are common and mostly harmless. Another program may need some of them, so remove only what you understand. Residue does not look for leftover settings or personal files elsewhere.".into(),
            Mode::Check => {
                let high = self.pick(|f| f.level == Level::High && !f.familiar).len();
                let first = match high {
                    0 => "Nothing here deserves a closer look by Residue's rules. That isn't proof that this PC is clean.".to_string(),
                    1 => "1 thing deserves a closer look. Unusual doesn't mean bad: read the reasons, and look up names you don't recognise before you act.".into(),
                    n => format!("{n} things deserve a closer look. Unusual doesn't mean bad: read the reasons, and look up names you don't recognise before you act."),
                };
                let then = if self.before.is_empty() { "This was the first check. The next one will also show what is new.".into() } else { format!("Compared with the last check on {}.", self.before) };
                format!("{first} {then}")
            }
        }
    }
    pub fn when(&self) -> String {
        if self.mode == Mode::Check {
            format!("Checked on {}", self.after)
        } else {
            format!("Between {} and {}", self.before, self.after)
        }
    }
    pub fn nothing(&self) -> &'static str {
        if self.mode == Mode::Leftovers {
            "No leftovers found in the places Residue checks."
        } else {
            "Nothing changed in the places Residue checks."
        }
    }
}

impl Finding {
    /// The technical details, one per line.
    pub fn lines(&self) -> Vec<String> {
        if self.change == Kind::List {
            return self.entries();
        }
        let mut out = vec![];
        if !self.uses.is_empty() {
            out.push(format!("file: {}", self.text("command")));
            out.push(format!("used by: {}", self.uses.join(", ")));
        }
        if self.change == Kind::Changed {
            let or = |t: &str| if t.is_empty() { "(nothing)".to_string() } else { t.to_string() };
            out.extend(self.fields.iter().map(|f| format!("{}: {} -> {}", f.field, or(&f.before), or(&f.after))));
        } else {
            out.extend(fields(&self.detail).into_iter().filter(|(_, v)| !v.is_empty() && v != "False").map(|(k, v)| format!("{k}: {v}")));
        }
        out
    }
}
