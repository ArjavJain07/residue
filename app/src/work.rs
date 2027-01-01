//! One job at a time, with its progress, and the result that is on screen now.

use crate::{Plan, Reply};
use residue_core::explain::Explainer;
use residue_core::read::{Step, Watcher};
use residue_core::result::Outcome;
use residue_core::store::{load, Store};
use residue_core::watch::Running;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Clone)]
pub struct Shown {
    pub outcome: Outcome,
    /// Becomes part of the file names of copies.
    pub id: String,
    /// How many entries were read, to put the findings in proportion.
    pub total: usize,
}

pub struct Work {
    pub store: Store,
    busy: AtomicBool,
    shown: Mutex<Option<Arc<Shown>>>,
    plan: Mutex<Option<Plan>>,
    running: Mutex<Option<Running>>,
}

/// Gives the turn back, also when a job stops halfway.
struct Turn<'a>(&'a AtomicBool);
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Work {
    pub fn new(store: Store) -> Self {
        Work { store, busy: AtomicBool::new(false), shown: Mutex::default(), plan: Mutex::default(), running: Mutex::default() }
    }
    /// A new one for each job: files can change in between, so old answers about signatures must not be reused.
    pub fn explainer(&self) -> Explainer {
        Explainer::default()
    }
    pub fn read<T>(&self, app: &AppHandle, job: impl FnOnce(Watcher) -> Reply<T>) -> Reply<T> {
        if self.busy.swap(true, Ordering::Acquire) {
            return Err("Residue is still busy with something else.".into());
        }
        let _turn = Turn(&self.busy);
        // Thousands of files are read per second. The screen needs only some of that news.
        let last = Mutex::new((Instant::now() - Duration::from_secs(1), ""));
        job(&|step: Step| {
            let mut last = last.lock().unwrap();
            if last.1 != step.stage || step.done == step.total || last.0.elapsed() > Duration::from_millis(40) {
                *last = (Instant::now(), step.stage);
                let _ = app.emit("step", (step.stage, residue_core::text::clean(&step.label, "?"), step.done, step.total));
            }
        })
    }
    pub fn run(&self, app: &AppHandle, job: impl FnOnce(Watcher) -> Reply<Outcome>, id: &str) -> Reply<Arc<Shown>> {
        let outcome = self.read(app, job)?;
        let newest = if id == "check" { self.store.last_check() } else { self.store.part(id.trim_end_matches("-leftovers"), "after") };
        let total = load(&newest).map(|s| s.items.iter().filter(|i| i.area != "file").count()).unwrap_or(outcome.findings.len());
        Ok(self.show(Shown { outcome, id: id.into(), total }))
    }
    pub fn show(&self, shown: Shown) -> Arc<Shown> {
        let shown = Arc::new(shown);
        *self.shown.lock().unwrap() = Some(shown.clone());
        shown
    }
    pub fn shown(&self) -> Reply<Arc<Shown>> {
        self.shown.lock().unwrap().clone().ok_or_else(|| "There is no result to show.".into())
    }
    pub fn plan(&self, plan: Plan) {
        *self.plan.lock().unwrap() = Some(plan);
    }
    pub fn planned(&self) -> Option<Plan> {
        self.plan.lock().unwrap().clone()
    }
    pub fn started(&self, running: Running) {
        *self.running.lock().unwrap() = Some(running);
    }
    pub fn installer_open(&self) -> bool {
        self.running.lock().unwrap().as_ref().is_some_and(Running::is_open)
    }
}
