//! Residue for the command line. The window uses the same engine.

use residue_core::areas::AREAS;
use residue_core::explain::Explainer;
use residue_core::model::{Mode, Snapshot};
use residue_core::read::{self, Step};
use residue_core::result::{self, Outcome};
use residue_core::store::{is_plain_name, load, new_name, without_date, Store};
use residue_core::text::clean;
use residue_core::{actions, report, share, watch};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "Residue shows what a program really changed on your PC. It only reads.

  residue check            look at this PC now, and at what is new since the last check
  residue watch FILE       take a snapshot, start the installer FILE, compare
  residue leftovers        after uninstalling: show what the program left behind
  residue share            make a copy without your private details, to ask for help

  residue know NAME        stop pointing out something you recognise
  residue forget NAME      point it out again

  residue before           take a snapshot, then install your program yourself
  residue after            compare, and open the report
  residue show             list everything Residue reads
  residue compare A B      compare two snapshot files

Options:
  --name NAME      which install, for before, after, leftovers and share
  --args TEXT      what to hand to the installer, for watch
  --folder DIR     where snapshots are kept (usually %LOCALAPPDATA%\\Residue Snapshots)
  --deep           fingerprint whole files, which is slower and more thorough
  --force          replace an existing \"before\" snapshot
  --json           print the result as JSON
  --no-open        do not open the report
  --no-prompt      do not wait for a key press";

#[derive(Default)]
struct Options {
    words: Vec<String>,
    name: Option<String>,
    arguments: String,
    folder: Option<PathBuf>,
    deep: bool,
    force: bool,
    json: bool,
    no_open: bool,
    no_prompt: bool,
}
type Done = Result<(), String>;

fn parse() -> Result<Options, String> {
    let mut o = Options::default();
    let mut given = std::env::args().skip(1);
    while let Some(a) = given.next() {
        // Both "--name x" and "--name=x" work.
        let (a, mut inline) = match a.split_once('=') {
            Some((key, v)) if key.starts_with("--") => (key.to_string(), Some(v.to_string())),
            _ => (a, None),
        };
        let mut value = || inline.take().or_else(|| given.next()).ok_or(format!("{a} needs a value."));
        match a.as_str() {
            "--name" => {
                let n = value()?;
                if !is_plain_name(&n) {
                    return Err("A name may contain letters, digits, spaces, dots, - and _.".into());
                }
                o.name = Some(n);
            }
            "--args" => o.arguments = value()?,
            "--folder" => o.folder = Some(value()?.into()),
            "--deep" => o.deep = true,
            "--force" => o.force = true,
            "--json" => o.json = true,
            "--no-open" => o.no_open = true,
            "--no-prompt" => o.no_prompt = true,
            "--help" | "-h" | "/?" => o.words.insert(0, "help".into()),
            "--version" => o.words.insert(0, "version".into()),
            other if other.starts_with("--") => return Err(format!("Residue does not know {other}. Run \"residue help\".")),
            _ => o.words.push(a),
        }
    }
    Ok(o)
}

struct Cli {
    o: Options,
    store: Store,
    ex: Explainer,
}

/// 31 red, 33 yellow, 36 cyan, 90 grey, 1 bold
fn paint(text: &str, color: u8) {
    let text = clean(text, "?");
    if std::io::stdout().is_terminal() {
        println!("\x1b[{color}m{text}\x1b[0m")
    } else {
        println!("{text}")
    }
}
fn progress(s: Step) {
    if std::io::stderr().is_terminal() {
        let text = if s.stage == "done" {
            String::new()
        } else {
            format!("{} of {}  {}", s.done, s.total, clean(&s.label, "?").chars().take(50).collect::<String>())
        };
        let _ = write!(std::io::stderr().lock(), "\r\x1b[2K{text}");
    }
}
fn end_progress() {
    progress(Step { stage: "done", label: String::new(), done: 0, total: 0 });
}
fn ask(text: &str) {
    print!("{text} ");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut String::new());
}

impl Cli {
    fn say(&self, text: &str) {
        if !self.o.json {
            paint(text, 90);
        }
    }
    fn name(&self) -> String {
        self.o.name.clone().unwrap_or_else(|| "default".into())
    }

    fn print(&self, result: &Outcome) {
        if result.mode != Mode::Changes {
            paint(&result.heading(), 1);
            paint(&result.intro(), 0);
        }
        result.warnings.iter().for_each(|w| paint(&format!("Note: {w}"), 33));
        if result.findings.is_empty() {
            paint(result.nothing(), 32);
        }
        for g in result.groups() {
            let color = match g.key {
                "high" => 31,
                "notice" => 33,
                "new" => 36,
                _ => 90,
            };
            println!();
            paint(&format!("{} ({})", g.title.to_uppercase(), g.findings.len()), color);
            if !g.about.is_empty() {
                paint(&format!("  {}", g.about), 90);
            }
            for f in g.findings.iter().map(|i| &result.findings[*i]) {
                paint(&format!("  {}, {}: {}", f.label, f.status, f.name), 0);
                for extra in [f.note.as_str(), &f.known].iter().filter(|t| !t.is_empty()) {
                    paint(&format!("      {extra}"), 90);
                }
                if !f.publisher.is_empty() {
                    paint(&format!("      signed by {}", f.publisher), 90);
                }
                f.clues.iter().for_each(|c| paint(&format!("      ! {c}"), color));
                if g.key != "other" && !result.program.is_empty() && f.link.is_empty() {
                    paint(&format!("      no clear link to {}", result.program), 90);
                }
            }
        }
        println!();
    }
    fn open(&self, file: &Path) {
        if !self.o.no_open {
            if let Err(e) = actions::open(&file.to_string_lossy(), "") {
                paint(&e, 33);
            }
        }
    }
    fn publish(&self, result: &Outcome, file: &str) -> Done {
        end_progress();
        if self.o.json {
            println!("{}", serde_json::to_string_pretty(result).map_err(|e| e.to_string())?);
            return Ok(());
        }
        self.print(result);
        let file = self.store.file(file);
        self.store.save(&file, &report::report(result))?;
        println!("Report: {}", file.display());
        self.open(&file);
        Ok(())
    }

    /// Finds the install that is meant: by --name, by part of its name, or the only one there is.
    fn install(&self, command: &str) -> Result<String, String> {
        if let Some(name) = &self.o.name {
            return Ok(name.clone());
        }
        let all: Vec<String> = self.store.installs().into_iter().filter(|i| !i.unfinished).map(|i| i.name).collect();
        if all.is_empty() {
            return Err(
                "There is no saved install to check. Residue has to watch a program being installed first: residue watch FILE".into()
            );
        }
        let part = self.o.words.get(1).map(|w| w.to_lowercase()).unwrap_or_default();
        let found: Vec<&String> = all.iter().filter(|n| n.to_lowercase().contains(&part)).collect();
        // Of several installs of the same file, the newest one counts.
        match found.first() {
            None => Err(format!("No saved install has \"{part}\" in its name. There are: {}", all.join(", "))),
            Some(first) if found.len() == 1 || (!part.is_empty() && found.iter().all(|n| without_date(n) == without_date(first))) => {
                Ok(first.to_string())
            }
            Some(first) => {
                Err(format!("Say which install to check, for example: residue {command} --name \"{first}\"\nThere are: {}", all.join(", ")))
            }
        }
    }

    fn watch(&self) -> Done {
        let given = self.o.words.get(1).ok_or(r"Name the installer: residue watch C:\Users\you\Downloads\setup.exe")?;
        let path = std::path::absolute(given).map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        watch::check_installer(&path)?;
        let about = watch::about_installer(&self.ex, &path);
        let name = self.o.name.clone().unwrap_or_else(|| new_name(&path));
        self.free(&name)?;
        self.say(&format!("Installer: {path}"));
        self.say(&if about.signer.is_empty() {
            "It has no valid signature, so Windows cannot confirm who made it.".to_string()
        } else {
            format!("Signed by {}", about.signer)
        });
        self.say("It will really run. Residue shows what it changes but does not protect you from it.");
        watch::before(&self.store, &name, Some(about), self.o.deep, &progress)?;
        end_progress();
        self.say("Starting the installer.");
        let running = watch::start(&path, &self.o.arguments)?;
        if self.o.json || self.o.no_prompt {
            running.wait();
        } else {
            ask("Finish installing, then come back here and press Enter.");
            if running.is_open() {
                ask("The installer still seems to be open. Close it and press Enter, or press Enter to compare anyway.");
            }
        }
        self.publish(&watch::after(&self.ex, &self.store, &name, &progress)?, &format!("{name}-report.html"))?;
        self.say(&format!("If you uninstall it later, see what it leaves behind: residue leftovers --name {name}"));
        Ok(())
    }
    fn free(&self, name: &str) -> Done {
        if self.store.part(name, "before").exists() && !self.o.force {
            return Err(format!(
                "A \"before\" snapshot called '{name}' already exists. Use --force to replace it, or --name to start another."
            ));
        }
        Ok(())
    }

    fn know(&self, known: bool) -> Done {
        let mut marks = self.store.marks()?;
        let Some(text) = self.o.words.get(1) else {
            if marks.is_empty() {
                println!("You have not marked anything as known.");
            }
            marks.values().for_each(|m| paint(&format!("  {} (since {})", m.name, m.since), 0));
            return Ok(());
        };
        if !known {
            let named: Vec<(String, String)> = marks.values().map(|m| (m.name.clone(), m.key.clone())).collect();
            for (name, key) in choose(named, text, &format!("Nothing you marked as known has \"{text}\" in its name."))? {
                marks.remove(&key);
                paint(&format!("Later checks point this out again: {name}"), 32);
            }
            return self.store.save_marks(&marks);
        }
        if !self.store.last_check().exists() {
            return Err("Run \"residue check\" first.".into());
        }
        // Only the entries with that name are looked at again, which takes a moment instead of a minute.
        let mut last = load(&self.store.last_check())?;
        last.items.retain(|i| i.area == "file" || i.name.to_lowercase().contains(&text.to_lowercase()));
        let result = result::check(&self.ex, &last, None, &marks, &read::quiet);
        let found = result.findings.into_iter().filter(|f| !f.mark.is_empty()).map(|f| (f.name.clone(), f)).collect();
        for (name, f) in choose(found, text, &format!("The last check pointed out nothing with \"{text}\" in its name."))? {
            self.store.set_known(&f, true)?;
            paint(&format!("Marked as known: {name}. Later checks list it under \"You know these\"."), 32);
        }
        Ok(())
    }

    fn show(&self) -> Done {
        let s = read::snapshot(self.o.deep, &progress);
        end_progress();
        if self.o.json {
            println!("{}", serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?);
            return Ok(());
        }
        for a in AREAS.iter().filter(|a| a.key != "file") {
            let mut names: Vec<&str> = s.items.iter().filter(|i| i.area == a.key).map(|i| i.name.as_str()).collect();
            if names.is_empty() {
                continue;
            }
            names.sort_by_cached_key(|n| n.to_lowercase());
            println!();
            paint(&format!("{} ({})", a.label, names.len()), 36);
            paint(&format!("  {}", a.what), 90);
            names.iter().for_each(|n| paint(&format!("  {n}"), 0));
        }
        self.unread(&s);
        Ok(())
    }
    fn unread(&self, s: &Snapshot) {
        s.unread.iter().for_each(|(place, why)| self.say(&result::unread_text(place, why)));
    }

    fn run(&self) -> Done {
        let command = self.o.words.first().map_or("help", |w| w.as_str());
        match command {
            "help" => println!("{HELP}"),
            "version" => println!("Residue {}", env!("CARGO_PKG_VERSION")),
            "watch" => self.watch()?,
            "before" => {
                let name = self.name();
                self.free(&name)?;
                let s = watch::before(&self.store, &name, None, self.o.deep, &progress)?;
                end_progress();
                self.unread(&s);
                let same = if name == "default" { String::new() } else { format!(" --name {name}") };
                self.say(&format!("Saved {} items. Now install your program, then run: residue after{same}", s.items.len()));
                if !s.admin {
                    self.say("Tip: to see everything, run both steps as administrator.");
                }
            }
            "after" => {
                let name = self.name();
                if !self.store.part(&name, "before").exists() {
                    return Err(format!("There is no \"before\" snapshot called '{name}'. Run \"residue before\" first."));
                }
                self.publish(&watch::after(&self.ex, &self.store, &name, &progress)?, &format!("{name}-report.html"))?;
            }
            "check" => self.publish(&watch::check(&self.ex, &self.store, self.o.deep, &progress)?, "check-report.html")?,
            "know" => self.know(true)?,
            "forget" => self.know(false)?,
            "leftovers" => {
                let name = self.install(command)?;
                self.say(&format!("Checking what is left of: {name}"));
                self.publish(&watch::leftovers(&self.ex, &self.store, &name, &progress)?, &format!("{name}-leftovers.html"))?;
            }
            "share" => {
                let name = self.install(command)?;
                let copy = self.store.file(&format!("{name}-share.txt"));
                let result = watch::again(&self.ex, &self.store, &name, &progress)?;
                end_progress();
                self.store.save(&copy, &share::share_text(&result))?;
                println!(
                    "Copy for sharing: {}\nRead it before you post it. Residue cannot recognise every private detail.",
                    copy.display()
                );
                self.open(&copy);
            }
            "compare" => {
                let [_, a, b] = self.o.words.as_slice() else {
                    return Err("Give two snapshot files: residue compare before.json after.json".into());
                };
                let result = result::changes(&self.ex, &load(Path::new(a))?, &load(Path::new(b))?, &progress);
                self.publish(&result, "compare-report.html")?;
            }
            "show" => self.show()?,
            other => return Err(format!("Residue does not know \"{other}\". Run \"residue help\".")),
        }
        Ok(())
    }
}

fn choose<T>(things: Vec<(String, T)>, text: &str, nothing: &str) -> Result<Vec<(String, T)>, String> {
    let text = text.to_lowercase();
    let (exact, part): (Vec<_>, Vec<_>) =
        things.into_iter().filter(|t| t.0.to_lowercase().contains(&text)).partition(|t| t.0.to_lowercase() == text);
    match (exact.len(), part.len()) {
        (0, 0) => Err(nothing.into()),
        (0, 1) => Ok(part),
        (0, _) => Err(format!(
            "Several names match: {}. Use a whole name in quotes.",
            part.iter().map(|t| clean(&t.0, "?")).collect::<Vec<_>>().join(", ")
        )),
        _ => Ok(exact),
    }
}

fn main() -> ExitCode {
    let outcome = parse().and_then(|o| {
        let store = o.folder.as_ref().map_or_else(Store::usual, |f| Store::new(std::path::absolute(f).unwrap_or_else(|_| f.clone())));
        Cli { o, store, ex: Explainer::default() }.run()
    });
    if let Err(e) = outcome {
        end_progress();
        let _ = writeln!(std::io::stderr(), "{}", e.lines().map(|l| clean(l, "?")).collect::<Vec<_>>().join("\n"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
