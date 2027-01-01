//! The window of Residue. All reading and explaining happens in `residue-core`; this only connects it to the screen.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod work;

use residue_core::actions::{self, Action};
use residue_core::model::{Finding, Installer, Kind, Level, Mode};
use residue_core::read::is_admin;
use residue_core::report::report;
use residue_core::result::{Group, Outcome};
use residue_core::share::share_text;
use residue_core::store::{Install, Store};
use residue_core::watch;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use work::{Shown, Work};

type Reply<T> = Result<T, String>;

/// A file handed over at the start, for example by dropping an installer on Residue's icon.
struct Given(Mutex<Option<String>>);

#[derive(Serialize)]
struct Start {
    version: &'static str,
    admin: bool,
    folder: String,
    installs: Vec<Install>,
    last_check: Option<Summary>,
    given: Option<String>,
}
/// What the start page says about the last check.
#[derive(Serialize, serde::Deserialize, Clone)]
struct Summary {
    when: String,
    total: usize,
    high: usize,
    notice: usize,
}

fn summary_file(store: &Store) -> PathBuf {
    store.file("last-summary.json")
}
fn save_summary(store: &Store, shown: &Shown) {
    let o = &shown.outcome;
    let count = |level| o.findings.iter().filter(|f| f.level == level && !f.familiar).count();
    let s = Summary { when: o.after.clone(), total: shown.total, high: count(Level::High), notice: count(Level::Notice) };
    // Only a convenience for the start page, so a failure here must not spoil a finished check.
    if let Ok(text) = serde_json::to_string(&s) {
        let _ = store.save(&summary_file(store), &text);
    }
}

#[tauri::command]
fn start(work: State<Work>, given: State<Given>) -> Start {
    let last = std::fs::read_to_string(summary_file(&work.store)).ok().and_then(|t| serde_json::from_str(&t).ok());
    Start {
        version: env!("CARGO_PKG_VERSION"),
        admin: is_admin(),
        folder: work.store.folder.to_string_lossy().into_owned(),
        installs: work.store.installs(),
        last_check: if work.store.last_check().exists() { last } else { None },
        given: given.0.lock().unwrap().take(),
    }
}

// ---------------------------------------------------------------- What the window shows of a result

#[derive(Serialize)]
struct Row {
    label: String,
    status: String,
    name: String,
    level: Level,
    publisher: String,
    clue: String,
    note: String,
    familiar: bool,
    list: bool,
}
#[derive(Serialize)]
struct View {
    mode: Mode,
    heading: String,
    when: String,
    intro: String,
    nothing: &'static str,
    warnings: Vec<String>,
    total: usize,
    groups: Vec<Group>,
    rows: Vec<Row>,
}
/// Names come from other programs. Invisible characters could make one look like another.
fn tidy(text: &str) -> String {
    residue_core::text::clean(text, "?")
}
fn view(shown: &Shown) -> View {
    let o = &shown.outcome;
    let row = |f: &Finding| Row {
        label: f.label.clone(),
        status: f.status.clone(),
        name: tidy(&f.name),
        level: f.level,
        publisher: tidy(&f.publisher),
        clue: f.clues.first().map(|c| tidy(c)).unwrap_or_default(),
        note: f.note.clone(),
        familiar: f.familiar,
        list: f.change == Kind::List,
    };
    View {
        mode: o.mode,
        heading: tidy(&o.heading()),
        when: o.when(),
        intro: o.intro(),
        nothing: o.nothing(),
        warnings: o.warnings.clone(),
        total: shown.total,
        groups: o.groups(),
        rows: o.findings.iter().map(row).collect(),
    }
}

/// Everything about one finding. Asked for when somebody opens it, because looking up its files takes a moment.
#[derive(Serialize)]
struct Details {
    clues: Vec<String>,
    known: String,
    note: String,
    what: String,
    why: String,
    undo: String,
    link: Option<String>,
    program: String,
    attack: String,
    lines: Vec<String>,
    actions: Vec<Action>,
    removed: bool,
    can_mark: bool,
    familiar: bool,
}
fn finding(o: &Outcome, index: usize) -> Reply<&Finding> {
    o.findings.get(index).ok_or_else(|| "That entry is no longer there.".into())
}
#[tauri::command(async)]
fn details(work: State<Work>, index: usize) -> Reply<Details> {
    let shown = work.shown()?;
    let o = &shown.outcome;
    let f = finding(o, index)?;
    let removed = f.change == Kind::Removed;
    let apart = o.groups().iter().any(|g| g.key == "other" && g.findings.contains(&index));
    Ok(Details {
        clues: f.clues.iter().map(|c| tidy(c)).collect(),
        known: f.known.clone(),
        note: f.note.clone(),
        what: f.what.clone(),
        why: f.why.clone(),
        undo: if removed { String::new() } else { f.undo.clone() },
        link: (!o.program.is_empty() && (!apart || !f.link.is_empty())).then(|| tidy(&f.link)),
        program: tidy(&o.program),
        attack: f.attack.clone(),
        lines: f.lines().iter().map(|l| tidy(l)).collect(),
        actions: actions::actions(f),
        removed,
        can_mark: !f.mark.is_empty(),
        familiar: f.familiar,
    })
}
/// The window names an action by its position. It can never hand over a path or an address of its own.
#[tauri::command(async)]
fn act(work: State<Work>, index: usize, action: usize) -> Reply<()> {
    let shown = work.shown()?;
    let all = actions::actions(finding(&shown.outcome, index)?);
    actions::run(all.get(action).ok_or("That button is no longer there.")?)
}
#[tauri::command(async)]
fn explain_technique(work: State<Work>, index: usize) -> Reply<()> {
    let shown = work.shown()?;
    let id = &finding(&shown.outcome, index)?.attack;
    if id.is_empty() {
        return Err("There is no page for this.".into());
    }
    actions::open(&format!("https://attack.mitre.org/techniques/{}/", id.replace('.', "/")), "")
}
#[tauri::command(async)]
fn know(work: State<Work>, index: usize, known: bool) -> Reply<View> {
    let mut shown = (*work.shown()?).clone();
    work.store.set_known(finding(&shown.outcome, index)?, known)?;
    let f = &mut shown.outcome.findings[index];
    f.familiar = known;
    f.note.clear();
    if shown.outcome.mode == Mode::Check {
        save_summary(&work.store, &shown);
    }
    Ok(view(&work.show(shown)))
}

// ---------------------------------------------------------------- The jobs

#[tauri::command(async)]
fn check(app: AppHandle, work: State<Work>, deep: bool) -> Reply<View> {
    let shown = work.run(&app, |w| watch::check(&work.explainer(), &work.store, deep, w), "check")?;
    save_summary(&work.store, &shown);
    Ok(view(&shown))
}

/// The installer that is about to be watched, or is running now.
#[derive(Serialize, Clone)]
pub struct Plan {
    pub path: String,
    pub about: Installer,
}
#[tauri::command(async)]
async fn choose_installer(app: AppHandle) -> Option<String> {
    let (send, receive) = std::sync::mpsc::channel();
    let window = app.get_webview_window("main")?;
    app.dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose an installer")
        .add_filter("Installers", &["exe", "msi", "bat", "cmd"])
        .pick_file(move |f| {
            let _ = send.send(f);
        });
    tauri::async_runtime::spawn_blocking(move || receive.recv().ok().flatten())
        .await
        .ok()
        .flatten()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}
#[tauri::command(async)]
fn plan_install(work: State<Work>, path: String) -> Reply<Plan> {
    watch::check_installer(&path)?;
    let plan = Plan { about: watch::about_installer(&work.explainer(), &path), path };
    work.plan(plan.clone());
    Ok(plan)
}
/// Takes the first snapshot and then starts the installer that `plan_install` showed.
#[tauri::command(async)]
fn begin_install(app: AppHandle, work: State<Work>, deep: bool) -> Reply<String> {
    let plan = work.planned().ok_or("Choose an installer first.")?;
    let name = residue_core::store::new_name(&plan.path);
    work.read(&app, |w| watch::before(&work.store, &name, Some(plan.about.clone()), deep, w).map(|_| ()))?;
    match watch::start(&plan.path, "") {
        Ok(running) => work.started(running),
        Err(e) => {
            // Nothing was installed, so this snapshot has no use.
            let _ = work.store.forget_install(&name);
            return Err(e);
        }
    }
    Ok(name)
}
#[tauri::command]
fn installer_open(work: State<Work>) -> bool {
    work.installer_open()
}
#[tauri::command(async)]
fn finish_install(app: AppHandle, work: State<Work>, name: String) -> Reply<View> {
    plain(&name)?;
    let shown = work.run(&app, |w| watch::after(&work.explainer(), &work.store, &name, w), &name)?;
    Ok(view(&shown))
}
#[tauri::command(async)]
fn open_install(app: AppHandle, work: State<Work>, name: String) -> Reply<View> {
    plain(&name)?;
    let shown = work.run(&app, |w| watch::again(&work.explainer(), &work.store, &name, w), &name)?;
    Ok(view(&shown))
}
#[tauri::command(async)]
fn check_leftovers(app: AppHandle, work: State<Work>, name: String) -> Reply<View> {
    plain(&name)?;
    let shown = work.run(&app, |w| watch::leftovers(&work.explainer(), &work.store, &name, w), &format!("{name}-leftovers"))?;
    Ok(view(&shown))
}
#[tauri::command(async)]
fn forget_install(work: State<Work>, name: String) -> Reply<Vec<Install>> {
    work.store.forget_install(&name)?;
    Ok(work.store.installs())
}
fn plain(name: &str) -> Reply<()> {
    if residue_core::store::is_plain_name(name) {
        Ok(())
    } else {
        Err("That is not the name of a saved install.".into())
    }
}

// ---------------------------------------------------------------- Copies and settings

#[tauri::command(async)]
fn share(work: State<Work>) -> Reply<String> {
    Ok(share_text(&work.shown()?.outcome))
}
#[tauri::command(async)]
fn open_shared(work: State<Work>, text: String) -> Reply<()> {
    let file = work.store.file(&format!("{}-share.txt", work.shown()?.id));
    work.store.save(&file, &text)?;
    actions::open(&file.to_string_lossy(), "")
}
#[tauri::command(async)]
fn open_report(work: State<Work>) -> Reply<()> {
    let shown = work.shown()?;
    let file = work.store.file(&format!("{}-report.html", shown.id));
    work.store.save(&file, &report(&shown.outcome))?;
    actions::open(&file.to_string_lossy(), "")
}
#[tauri::command(async)]
fn open_folder(work: State<Work>) -> Reply<()> {
    std::fs::create_dir_all(&work.store.folder).map_err(|e| e.to_string())?;
    actions::open(&work.store.folder.to_string_lossy(), "")
}
#[tauri::command(async)]
fn open_project() -> Reply<()> {
    actions::open("https://github.com/ArjavJain07/residue", "")
}
#[tauri::command(async)]
async fn bring_in(app: AppHandle) -> Reply<Option<usize>> {
    let (send, receive) = std::sync::mpsc::channel();
    let window = app.get_webview_window("main").ok_or("The window is gone.")?;
    app.dialog().file().set_parent(&window).set_title("Choose the folder of the older version").pick_folder(move |f| {
        let _ = send.send(f);
    });
    let folder =
        tauri::async_runtime::spawn_blocking(move || receive.recv().ok().flatten()).await.ok().flatten().and_then(|f| f.into_path().ok());
    match folder {
        Some(f) => app.state::<Work>().store.bring_in(&f).map(Some),
        None => Ok(None),
    }
}
/// Windows asks for permission. If the answer is no, this window simply stays.
#[tauri::command(async)]
fn restart_as_admin(app: AppHandle) -> Reply<()> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    actions::open_as_admin(&me.to_string_lossy(), "--elevated")?;
    app.exit(0);
    Ok(())
}
/// The page calls this once it is drawn, so nobody sees an empty window.
#[tauri::command]
fn ready(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn file_in(arguments: impl Iterator<Item = String>) -> Option<String> {
    arguments.skip(1).find(|a| !a.starts_with("--")).and_then(|a| std::path::absolute(a).ok()).map(|p| p.to_string_lossy().into_owned())
}

fn main() {
    let mut app = tauri::Builder::default();
    // The elevated window starts while the ordinary one is still closing, so it must not hand over to it.
    if !std::env::args().any(|a| a == "--elevated") {
        app = app.plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            if let Some(file) = file_in(arguments.into_iter()) {
                let _ = app.emit("dropped", file);
            }
        }));
    }
    // Tests use their own folder, so they never touch somebody's real snapshots.
    let store = std::env::var_os("RESIDUE_FOLDER").map_or_else(Store::usual, Store::new);
    app.plugin(tauri_plugin_dialog::init())
        .manage(Work::new(store))
        .manage(Given(Mutex::new(file_in(std::env::args()))))
        .invoke_handler(tauri::generate_handler![
            start,
            ready,
            check,
            details,
            act,
            explain_technique,
            know,
            choose_installer,
            plan_install,
            begin_install,
            installer_open,
            finish_install,
            open_install,
            check_leftovers,
            forget_install,
            share,
            open_shared,
            open_report,
            open_folder,
            open_project,
            bring_in,
            restart_as_admin
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(e) = event {
                let _ = match e {
                    DragDropEvent::Enter { .. } => window.emit("dragging", true),
                    DragDropEvent::Drop { paths, .. } => match paths.first() {
                        Some(p) => window.emit("dropped", p.to_string_lossy()),
                        None => window.emit("dragging", false),
                    },
                    DragDropEvent::Leave => window.emit("dragging", false),
                    _ => Ok(()),
                };
            }
        })
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
