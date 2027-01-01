//! Runs an installer and keeps the snapshots from before and after it.

use crate::explain::Explainer;
use crate::model::{Installer, Snapshot};
use crate::read::{snapshot, Step, Watcher};
use crate::result::{self, Outcome};
use crate::store::{load, Fallible, Store};
use crate::text::{file_exists, file_name, windows_dir};
use crate::{re, trust};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn check_installer(path: &str) -> Fallible<()> {
    if !re!(r"\.(exe|msi|bat|cmd)$").is_match(path) {
        return Err("Residue can start .exe, .msi, .bat and .cmd files. For anything else, take the two snapshots yourself.".into());
    }
    if !file_exists(path) {
        return Err(format!("There is no such file on this PC: {path}"));
    }
    Ok(())
}
/// Read before it runs, because some installers delete themselves.
pub fn about_installer(ex: &Explainer, path: &str) -> Installer {
    let mut info = trust::version_info(path, &["ProductName", "CompanyName"]).into_iter();
    Installer {
        file: file_name(path).into(),
        product: info.next().unwrap_or_default(),
        company: info.next().unwrap_or_default(),
        signer: ex.signers.get(path).valid().unwrap_or("").into(),
    }
}

/// A program that was started and may still be running.
pub struct Running(HANDLE);
// SAFETY: a process handle may be used from any thread.
unsafe impl Send for Running {}
unsafe impl Sync for Running {}
impl Running {
    /// An installer with administrator rights may refuse to say. The person at the keyboard decides then.
    pub fn is_open(&self) -> bool {
        // SAFETY: the handle stays open until `drop`.
        !self.0.is_invalid() && unsafe { WaitForSingleObject(self.0, 0) } == WAIT_TIMEOUT
    }
    pub fn wait(&self) {
        if !self.0.is_invalid() {
            // SAFETY: as above.
            unsafe { WaitForSingleObject(self.0, u32::MAX) };
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: closed exactly once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Opens the installer the way a double-click does, so Windows shows its usual warnings and questions.
pub fn start(path: &str, arguments: &str) -> Fallible<Running> {
    let (program, arguments) = if re!(r"\.msi$").is_match(path) {
        (format!(r"{}\System32\msiexec.exe", windows_dir()), format!("/i \"{path}\" {arguments}"))
    } else {
        (path.to_string(), arguments.to_string())
    };
    let folder = path.rsplit_once('\\').map_or("", |p| p.0);
    let (file, parameters, directory) = (HSTRING::from(program), HSTRING::from(arguments.trim()), HSTRING::from(folder));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts live until the call returns.
    unsafe { ShellExecuteExW(&mut info) }
        .map_err(|e| format!("The installer did not start, so there is nothing to compare. {}", e.message()))?;
    Ok(Running(info.hProcess))
}

// ---------------------------------------------------------------- The steps, for the window and the command line

pub fn before(store: &Store, name: &str, installer: Option<Installer>, deep: bool, watch: Watcher) -> Fallible<Snapshot> {
    let mut s = snapshot(deep, watch);
    // Kept here too, so the comparison can still be finished after a restart.
    s.installer = installer;
    store.save_snapshot(&store.part(name, "before"), &s)?;
    Ok(s)
}
pub fn after(ex: &Explainer, store: &Store, name: &str, watch: Watcher) -> Fallible<Outcome> {
    let before = load(&store.part(name, "before"))?;
    // Fingerprint the same way as last time, or they can't be compared.
    let mut now = snapshot(before.is_deep(), watch);
    now.installer = before.installer.clone();
    store.save_snapshot(&store.part(name, "after"), &now)?;
    Ok(result::changes(ex, &before, &now, watch))
}
/// Shows a saved install again, without reading the PC.
pub fn again(ex: &Explainer, store: &Store, name: &str, watch: Watcher) -> Fallible<Outcome> {
    Ok(result::changes(ex, &load(&store.part(name, "before"))?, &load(&store.part(name, "after"))?, watch))
}
pub fn leftovers(ex: &Explainer, store: &Store, name: &str, watch: Watcher) -> Fallible<Outcome> {
    let (before, after) = (load(&store.part(name, "before"))?, load(&store.part(name, "after"))?);
    let now = snapshot(before.is_deep(), watch);
    Ok(result::leftovers(ex, &before, &after, &now, watch))
}
pub fn check(ex: &Explainer, store: &Store, deep: bool, watch: Watcher) -> Fallible<Outcome> {
    let file = store.last_check();
    let mut notes = vec![];
    let last = if file.exists() {
        load(&file).map_err(|_| notes.push("The last check could not be read, so there is nothing to compare with.".to_string())).ok()
    } else {
        None
    };
    let marks = store.marks().unwrap_or_else(|e| {
        notes.insert(0, e);
        Default::default()
    });
    let now = snapshot(deep || last.as_ref().is_some_and(Snapshot::is_deep), watch);
    let mut outcome = result::check(ex, &now, last.as_ref(), &marks, watch);
    notes.append(&mut outcome.warnings);
    outcome.warnings = notes;
    store.save_snapshot(&file, &now)?;
    watch(Step { stage: "done", label: String::new(), done: 1, total: 1 });
    Ok(outcome)
}
