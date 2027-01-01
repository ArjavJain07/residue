//! The rules of Residue, tried with made-up input. These follow the tests of the PowerShell version one by one.

use residue_core::actions::actions;
use residue_core::areas::AREAS;
use residue_core::explain::{known_names, Explainer};
use residue_core::model::*;
use residue_core::read::files::{fingerprint, used_by};
use residue_core::read::{apps, explorer, quiet, Found};
use residue_core::report::report;
use residue_core::result::{changes, check, leftovers, Outcome};
use residue_core::share::share_text;
use residue_core::store::{is_plain_name, load, new_name, Marks, Store};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn notepad() -> String {
    format!(r"{}\System32\notepad.exe", std::env::var("SystemRoot").unwrap())
}
fn item(area: &str, id: &str, name: &str, detail: &[(&str, &str)]) -> Item {
    let detail: Vec<(&str, Value)> = detail.iter().map(|(k, v)| (*k, json!(v))).collect();
    Item::new(area, id, name, &detail)
}
fn program(name: &str, publisher: &str, folder: &str) -> Item {
    let mut p = item("program", name, name, &[("publisher", publisher), ("version", "1")]);
    p.folder = Some(folder.into());
    p
}
fn snap(items: &[Item]) -> Snapshot {
    let areas = AREAS.iter().map(|a| a.key.to_string()).collect();
    Snapshot {
        format: SNAPSHOT_FORMAT.into(),
        taken: "now".into(),
        admin: true,
        areas: Some(areas),
        unread: Default::default(),
        skipped: Default::default(),
        items: items.to_vec(),
        installer: None,
    }
}
fn with(mut s: Snapshot, file: &str, product: &str, company: &str, signer: &str) -> Snapshot {
    s.installer = Some(Installer { file: file.into(), product: product.into(), company: company.into(), signer: signer.into() });
    s
}
fn diff(a: &Snapshot, b: &Snapshot) -> Outcome {
    changes(&Explainer::default(), a, b, &quiet)
}
fn left(a: &Snapshot, b: &Snapshot, c: &Snapshot) -> Outcome {
    leftovers(&Explainer::default(), a, b, c, &quiet)
}
fn look(now: &Snapshot, last: Option<&Snapshot>, marks: &Marks) -> Outcome {
    check(&Explainer::default(), now, last, marks, &quiet)
}
fn only(i: Item) -> Finding {
    diff(&snap(&[]), &snap(&[i])).findings.remove(0)
}
fn keys(o: &Outcome) -> Vec<&str> {
    o.groups().iter().map(|g| g.key).collect()
}
fn names(o: &Outcome, want: impl Fn(&Finding) -> bool) -> Vec<String> {
    o.findings.iter().filter(|f| want(f)).map(|f| f.name.clone()).collect()
}

/// A folder that disappears after the test.
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("residue-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------- Comparing

#[test]
fn finds_added_removed_and_changed_entries() {
    let a = snap(&[item("startup", "a", "a", &[("command", "x")]), item("startup", "b", "b", &[("command", "x")])]);
    let b = snap(&[item("startup", "A", "a", &[("command", "y")]), item("startup", "c", "c", &[("command", "x")])]);
    let mut found: Vec<String> = diff(&a, &b).findings.iter().map(|f| format!("{} {}", f.name, f.change.word())).collect();
    found.sort();
    assert_eq!(found, ["a changed", "b removed", "c added"]);
}
#[test]
fn a_place_that_could_not_be_read_is_never_a_removal() {
    let a = snap(&[item("service", "s", "s", &[]), item("driver", "d", "d", &[]), item("startup", r"app\x\1", "x", &[])]);
    let mut b = snap(&[]);
    b.unread = [("service".to_string(), "broken".to_string()), ("app".into(), "broken".into())].into();
    let r = diff(&a, &b);
    assert!(r.findings.is_empty());
    assert!(r.warnings.iter().any(|w| w == "Could not read: Background service (broken)."));
}
#[test]
fn missing_rights_do_not_sound_like_a_fault() {
    let mut s = snap(&[]);
    s.unread = [("defender".to_string(), residue_core::read::NEEDS_ADMIN.to_string())].into();
    assert!(diff(&s, &s).warnings[0].contains("This is normal"));
    let mut other = snap(&[]);
    other.admin = false;
    assert!(diff(&snap(&[]), &other).warnings[0].contains("as administrator"));
}
#[test]
fn snapshots_of_older_versions_still_work() {
    let old = r#"{"format":"residue-snapshot-1","taken":"2026-01-01 at 10:00:00","admin":false,"unread":{},"skipped":{},"items":[{"area":"path","id":"you\\c:\\x","name":"C:\\x","detail":{"for":"you"}},{"area":"task","id":"\\t","name":null,"detail":{"hidden":false}}]}"#;
    let old: Snapshot = serde_json::from_str(old).unwrap();
    let r = diff(&old, &snap(&[old.items[0].clone(), old.items[1].clone(), item("explorer", "x", "x", &[])]));
    assert!(r.findings.is_empty());
    assert!(r.warnings.iter().any(|w| w.contains("File Explorer add-on (this snapshot was made by an older version")));
}

// ---------------------------------------------------------------- Clues

#[test]
fn clues_point_out_what_is_unusual() {
    let encoded = format!("powershell.exe -enc {}", "QQBC".repeat(8));
    type Case<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)], &'a str);
    let cases: [Case; 13] = [
        ("startup", "x", &[("command", r"C:\Users\me\AppData\Local\Temp\a.exe")], "temporary"),
        ("startup", "x", &[("command", &encoded)], "encoded"),
        ("startup", "x", &[("command", "mshta.exe https://x.example/a")], "web address"),
        ("task", "x", &[("command", r"wscript.exe C:\a.js")], "can run other code"),
        ("startup", "x", &[("command", r"C:\ProgramData\svchost.exe")], "not in the Windows folder"),
        ("service", "x", &[("command", r"%SystemRoot%\system32\svchost.exe -k a"), ("library", r"C:\Users\Public\a.dll")], "temporary"),
        ("task", "x", &[("hidden", "True")], "hidden"),
        ("defender", r"C:\", &[("kind", "path")], "very broad"),
        ("defender", ".exe", &[("kind", "extension")], "very broad"),
        ("extension", "x", &[("forced", "True")], "policy"),
        ("hosts", "www.paypal.com", &[("address", "1.2.3.4")], "payment"),
        ("app", "x", &[("source", "no signature found")], "no signature"),
        ("explorer", "x", &[("command", r"cmd.exe /c C:\a.bat")], "can run other code"),
    ];
    for (area, name, detail, wanted) in cases {
        let f = only(item(area, "id", name, detail));
        assert!(f.clues.iter().any(|c| c.contains(wanted)), "{area} {name}: {wanted} is not in {:?}", f.clues);
        assert_eq!(f.level, Level::High);
    }
}
#[test]
fn harmless_look_alikes_raise_no_clue() {
    let win = std::env::var("SystemRoot").unwrap();
    for i in [
        item("startup", "e", "e", &[("command", &format!(r"{win}\explorer.exe"))]),
        item("service", "s", "s", &[("command", &format!(r"{win}\System32\svchost.exe -k netsvcs"))]),
        item("hosts", "h", "reset.example", &[("address", "127.0.0.1")]),
        item("task", "t", "t", &[("command", "component {123}")]),
    ] {
        assert!(only(i.clone()).clues.is_empty(), "{}", i.name);
    }
}
#[test]
fn signatures_are_checked() {
    let dir = Temp::new("sign");
    let file = dir.0.join("plain.exe");
    fs::write(&file, "not a real program").unwrap();
    let plain = only(item("startup", "u", "u", &[("command", &format!("\"{}\"", file.display()))]));
    assert!(plain.clues.iter().any(|c| c.contains("not signed")), "{:?}", plain.clues);
    assert!(only(item("startup", "n", "n", &[("command", &notepad())])).publisher.starts_with("Microsoft"));
    // Microsoft's signature on PowerShell says nothing about the script it is told to run.
    assert_eq!(only(item("startup", "n", "n", &[("command", r"powershell.exe -File C:\x.ps1")])).publisher, "");
}
#[test]
fn a_program_that_was_changed_after_signing_is_not_trusted() {
    let dir = Temp::new("tamper");
    // This very common program carries its own signature, unlike most files of Windows.
    let from = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"];
    let Some(from) = from.iter().find(|p| fs::metadata(p).is_ok()) else { return };
    let mut bytes = fs::read(from).unwrap();
    let copy = dir.0.join("copy.exe");
    let found = |bytes: &[u8]| {
        fs::write(&copy, bytes).unwrap();
        only(item("startup", "e", "e", &[("command", &format!("\"{}\"", copy.display()))]))
    };
    assert!(found(&bytes).publisher.starts_with("Microsoft"));
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    let broken = found(&bytes);
    assert_eq!(broken.publisher, "");
    assert!(broken.clues.iter().any(|c| c.contains("changed after it was signed")), "{:?}", broken.clues);
}
#[test]
fn known_names_are_explained_only_if_the_signature_fits() {
    let service = |command: &str| only(item("service", "Spooler", "Print Spooler", &[("command", command)]));
    assert!(service(&format!(r"{}\System32\spoolsv.exe", std::env::var("SystemRoot").unwrap())).known.contains("printers"));
    assert_eq!(service(r"C:\nothing\spoolsv.exe").known, "");
}
#[test]
fn the_list_of_names_is_well_formed() {
    assert!(known_names().count() >= 50);
    for k in known_names() {
        assert!(["service", "driver", "startup", "task"].contains(&k.area), "{}", k.name);
        assert!(!k.name.is_empty() && !k.maker.is_empty() && k.text.ends_with('.'), "{}", k.name);
        assert!(!k.text.to_lowercase().contains("safe"), "{}", k.name);
    }
    let lines = include_str!("../names.txt").lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).count();
    assert_eq!(lines, known_names().count());
}
#[test]
fn fake_windows_tasks_are_caught() {
    let ex = Explainer::default();
    let task = |id: &str, command: &str| item("task", id, id.trim_start_matches('\\'), &[("command", command), ("hidden", "True")]);
    assert!(ex.is_windows_task(&task(r"\Microsoft\Windows\Defrag\ScheduledDefrag", r"%windir%\system32\defrag.exe -c -h -k -g -$")));
    for (id, command) in [
        (r"\Microsoft\Windows\Defrag\X", r"C:\ProgramData\defrag.exe"),
        (r"\Microsoft\Windows\Defrag\X", r"%windir%\system32\rundll32.exe C:\x\evil.dll,Run"),
        (r"\Microsoft\Windows\Defrag\X", r"powershell.exe -File a.ps1"),
        (r"\Microsoft\Windows\Defrag\X", r"%windir%\system32\notepad.exe C:\x\a.txt"),
        (r"\Other", r"%windir%\system32\defrag.exe"),
    ] {
        assert!(!ex.is_windows_task(&task(id, command)), "{command}");
    }
}

// ---------------------------------------------------------------- Links

#[test]
fn links_by_name_maker_and_folder() {
    let r = diff(
        &snap(&[]),
        &snap(&[
            program("Video Converter 4.1", "Contoso Ltd", r"C:\Program Files\VC"),
            item("task", "a", r"VideoConverter\Sync", &[("command", r"C:\x\a.exe")]),
            item("service", "b", "ContosoUpdater", &[("command", r"C:\x\b.exe")]),
            item("firewall", "c", "odd", &[("command", r"c:\program files\vc\c.exe")]),
            item("path", "d", r"C:\Program Files\VC", &[("for", "you")]),
        ]),
    );
    assert_eq!(r.program, "Video Converter 4.1");
    assert!(names(&r, |f| f.link.is_empty()).is_empty());
}
#[test]
fn background_changes_are_kept_apart() {
    let after = snap(&[
        item("task", "a", r"Microsoft\Windows\UpdateOrchestrator\Setup", &[("command", "component {1}")]),
        item("service", "b", "Video Card Service", &[("command", r"C:\x\v.exe")]),
        item("firewall", "c", "odd", &[("command", r"C:\Program Files\VCOther\c.exe")]),
        program("Video Converter", "Free Software Inc.", r"C:\Program Files\VC"),
    ]);
    let r = diff(&snap(&[]), &with(after, "Setup_x64.exe", "", "Microsoft Corporation", "Microsoft Corporation"));
    assert_eq!(names(&r, |f| !f.link.is_empty()), ["Video Converter"]);
    assert_eq!(keys(&r), ["info", "other"]);
}
#[test]
fn half_matching_names_do_not_count() {
    let r = diff(
        &snap(&[]),
        &snap(&[
            item("startup", r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run\Reader", "Reader", &[("command", &notepad())]),
            item("service", "VSInstaller", "Visual Studio Installer", &[("command", &notepad())]),
            program("Node.js", "Node.js Foundation", ""),
            program("Visual Studio Code", "", ""),
        ]),
    );
    let mut loose = names(&r, |f| f.link.is_empty());
    loose.sort();
    assert_eq!(loose, ["Reader", "Visual Studio Installer"]);
}
#[test]
fn risky_changes_and_new_drivers_stay_on_top() {
    let r =
        diff(&snap(&[]), &with(snap(&[item("defender", "d", r"C:\", &[("kind", "path")])]), "vlc-3.0.21-win64.exe", "VLC", "VideoLAN", ""));
    assert_eq!(keys(&r), ["high"]);
    assert!(report(&r).contains("none found"));
    let r = diff(
        &snap(&[]),
        &with(snap(&[item("driver", "wintun", "wintun", &[("command", r"C:\x\w.sys")])]), "vpn.msi", "Contoso VPN", "", ""),
    );
    assert_eq!(keys(&r), ["notice"]);
}
#[test]
fn an_automatic_update_is_not_the_installed_program() {
    let r = diff(&snap(&[program("Browser 130.2 (x64)", "Fabrikam", "")]), &snap(&[program("Browser 131.0 (x64)", "Fabrikam", "")]));
    assert_eq!(r.program, "");
}
#[test]
fn every_finding_is_in_exactly_one_group() {
    let items = [
        item("startup", "s", "s", &[("command", &notepad())]),
        item("path", "p", r"C:\q", &[]),
        item("cert", "c", "c", &[]),
        program("Zed", "Zed", ""),
    ];
    for r in [
        diff(&snap(&[]), &with(snap(&items), "zed.exe", "", "", "")),
        look(&snap(&items), None, &Marks::new()),
        look(&snap(&items), Some(&snap(&[])), &Marks::new()),
    ] {
        let mut all: Vec<usize> = r.groups().into_iter().flat_map(|g| g.findings).collect();
        all.sort();
        assert_eq!(all, (0..r.findings.len()).collect::<Vec<_>>());
    }
}

// ---------------------------------------------------------------- Files

#[test]
fn a_swapped_file_is_found_even_with_the_old_date() {
    let dir = Temp::new("swap");
    let file = dir.0.join("app.cmd");
    let entry = item("startup", "x", "My App", &[("command", &format!("\"{}\" /start", file.display()))]);
    let all = || [vec![entry.clone()], used_by(std::slice::from_ref(&entry), false, &quiet).items].concat();
    fs::write(&file, "echo one").unwrap();
    let date = fs::metadata(&file).unwrap().modified().unwrap();
    let before = snap(&all());
    assert!(diff(&before, &snap(&all())).findings.is_empty());
    fs::write(&file, "echo two").unwrap();
    fs::File::options().write(true).open(&file).unwrap().set_modified(date).unwrap();
    let r = diff(&before, &snap(&all()));
    assert_eq!((r.findings.len(), r.findings[0].area.as_str(), r.findings[0].change), (1, "file", Kind::Changed));
    assert_eq!(r.findings[0].uses, ["My App (starts when you sign in)"]);
    assert!(report(&r).contains("used by: My App"));
}
#[test]
fn deep_fingerprints_cover_the_middle_of_a_file() {
    let dir = Temp::new("deep");
    let file = dir.0.join("big.exe");
    let path = file.to_string_lossy();
    let prints = |byte: u8| {
        let mut bytes = vec![0u8; 400_000];
        bytes[200_000] = byte;
        fs::write(&file, bytes).unwrap();
        (fingerprint(&path, false).unwrap(), fingerprint(&path, true).unwrap())
    };
    let (a, b) = (prints(1), prints(2));
    assert_eq!(a.0, b.0);
    assert_ne!(a.1, b.1);
}
#[test]
fn an_update_looks_different_from_a_suspicious_swap() {
    let find = |old: &[(&str, &str)], new: &[(&str, &str)]| {
        let make = |print: &str, more: &[(&str, &str)]| {
            item(
                "file",
                r"c:\a\b.exe",
                "b.exe",
                &[&[("command", r"c:\a\b.exe"), ("size", print), ("fingerprint", &format!("quick:{print}"))], more].concat(),
            )
        };
        diff(&snap(&[make("1", old)]), &snap(&[make("2", new)])).findings.remove(0)
    };
    assert_eq!(find(&[("maker", "Contoso"), ("version", "1.0")], &[("maker", "Contoso"), ("version", "1.1")]).level, Level::Notice);
    let f = find(&[("maker", "Contoso"), ("version", "1.0")], &[("maker", ""), ("version", "1.0")]);
    assert_eq!((f.level, f.clues.len()), (Level::High, 2));
    assert!(find(&[("maker", "Contoso"), ("version", "1")], &[("maker", "Fabrikam"), ("version", "2")]).clues[0]
        .contains("from Contoso to Fabrikam"));
}

// ---------------------------------------------------------------- Readers

#[test]
fn browser_extensions_are_read_including_a_broken_one() {
    let dir = Temp::new("ext");
    let root = dir.0.join(r"Google\Chrome\User Data\Default\Extensions");
    for (n, text) in [("good", r#"{"name":"Notes","permissions":["tabs",{"usb":1}],"host_permissions":["<all_urls>"]}"#), ("broken", "{")] {
        fs::create_dir_all(root.join(n).join("1.0")).unwrap();
        fs::write(root.join(n).join(r"1.0\manifest.json"), text).unwrap();
    }
    let mut found = Found::default();
    apps::extensions_in(&mut found, &dir.0, &dir.0);
    found.items.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(found.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Notes", "broken"]);
    assert_eq!(found.items[0].text("permissions"), "tabs, <all_urls>");
    assert_eq!(found.skipped["extension"], 1);
}
#[test]
fn explorer_add_ons_are_listed_once_with_all_their_places() {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let name = format!(r"Software\ResidueTest-{}", std::process::id());
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let set = |path: &str, value: &str| root.create_subkey(format!(r"{name}\{path}")).unwrap().0.set_value("", &value).unwrap();
    let id = "{11111111-2222-3333-4444-555555555555}";
    set(r"*\shellex\ContextMenuHandlers\Zip Tool", id);
    set(r"Directory\shellex\ContextMenuHandlers\Zip Tool", id);
    set(r"*\shell\edit", "Edit with &Tool");
    set(r"*\shell\edit\command", &format!("\"{}\" \"%1\"", notepad()));
    set(r"Overlays\  Marks", id);
    set(r"*\shellex\ContextMenuHandlers\junk", "not an id");
    let mut out = Found::default();
    let read = explorer::add_ons_in(&mut out, &[&format!(r"HKCU\{name}")], &format!(r"HKCU\{name}\Overlays"));
    root.delete_subkey_all(&name).unwrap();
    read.unwrap();
    assert_eq!(out.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Zip Tool", "Edit with Tool"]);
    assert_eq!(out.items[0].text("where"), "directory (context menu), files (context menu), icon marks");
}
#[test]
fn app_packages_show_what_they_start_and_add() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?><Package xmlns="a" xmlns:d="d" xmlns:r="r"><Properties><DisplayName>ms-resource:Name</DisplayName><PublisherDisplayName>Contoso</PublisherDisplayName></Properties>
      <Applications><Application><Extensions>
      <d:Extension Category="windows.startupTask"><d:StartupTask TaskId="A" Enabled="false" DisplayName="Agent"/></d:Extension>
      <d:Extension Category="windows.startupTask"><d:StartupTask TaskId="B" Enabled="true" DisplayName="Off now"/></d:Extension>
      <d:Extension Category="windows.fileExplorerContextMenus"><d:FileExplorerContextMenus><d:ItemType Type="*"><d:Verb Id="v" Clsid="AB-1"/></d:ItemType><d:ItemType Type="Directory"><d:Verb Id="v" Clsid="ab-1"/></d:ItemType></d:FileExplorerContextMenus></d:Extension>
      </Extensions></Application></Applications><Capabilities><r:Capability Name="runFullTrust"/></Capabilities></Package>"#;
    let mut out = Found::default();
    let states = HashMap::from([("A".to_string(), 2), ("B".to_string(), 1)]);
    assert!(apps::manifest(&mut out, "Contoso.Tool_abc", "@{x}", "Microsoft Store", "", xml, &states));
    let found: Vec<String> = out.items.iter().map(|i| format!("{} {} {}", i.area, i.name, i.text("where"))).collect();
    assert_eq!(found, ["app Contoso.Tool ", "startup Agent ", "explorer Contoso.Tool directory, files (menu)"]);
    assert_eq!(out.items[0].text("access"), "full, like an ordinary program");
    assert!(!apps::manifest(&mut out, "x", "", "", "", "<Package>", &states));
}
#[test]
fn files_of_a_package_can_be_in_a_second_folder() {
    let dir = Temp::new("package");
    let store = dir.0.join("store");
    fs::create_dir_all(store.join("full")).unwrap();
    fs::write(store.join(r"full\AppxManifest.xml"), "x").unwrap();
    let text = |p: &PathBuf| p.to_string_lossy().into_owned();
    assert!(apps::package_file(&text(&dir.0), "full", "AppxManifest.xml", &text(&store))
        .unwrap()
        .ends_with(r"store\full\AppxManifest.xml"));
    assert!(apps::package_file(&text(&dir.0), "full", "other", &text(&store)).is_none());
}

// ---------------------------------------------------------------- Leftovers

fn contoso() -> [Item; 3] {
    [
        program("Contoso Player", "Contoso", ""),
        item("service", "ContosoSvc", "Contoso Player Service", &[("command", r"C:\Gone\svc.exe"), ("start", "automatic")]),
        item("startup", "other", "Unrelated", &[("command", &notepad())]),
    ]
}
fn dns(servers: &str) -> Item {
    item("dns", "eth", "Ethernet", &[("servers", servers)])
}
#[test]
fn leftovers_are_what_the_install_changed_and_is_still_so() {
    let [app, service, other] = contoso();
    let r = left(&snap(&[dns("1.1.1.1")]), &snap(&[app, service.clone(), other, dns("6.6.6.6")]), &snap(&[service, dns("6.6.6.6")]));
    let mut found: Vec<String> = r.findings.iter().map(|f| format!("{}={}", f.name, f.status)).collect();
    found.sort();
    assert_eq!(found, ["Contoso Player Service=still there", "Ethernet=still changed"]);
    let s = r.findings.iter().find(|f| f.area == "service").unwrap();
    assert!(s.note.contains("seems to be gone") && s.undo.contains("Disabled") && !s.link.is_empty());
    assert!(report(&r).contains("<h1>What Contoso Player left behind</h1>"));
}
#[test]
fn a_clean_uninstall_leaves_nothing() {
    let [app, service, _] = contoso();
    let r = left(&snap(&[dns("1.1.1.1")]), &snap(&[app, service, dns("6.6.6.6")]), &snap(&[dns("1.1.1.1")]));
    assert!(r.findings.is_empty() && report(&r).contains("No leftovers found"));
}
#[test]
fn later_additions_count_only_with_a_link() {
    let [app, _, other] = contoso();
    let later = item("task", r"\ContosoPlayerUpdate", "ContosoPlayerUpdate", &[("command", r"C:\Gone\u.exe")]);
    let r = left(&snap(&[]), &snap(&[app]), &snap(&[later, other]));
    assert_eq!(r.findings.iter().map(|f| f.status.as_str()).collect::<Vec<_>>(), ["appeared after the install"]);
}
#[test]
fn says_so_when_the_program_is_still_installed() {
    let [app, ..] = contoso();
    assert!(left(&snap(&[]), &snap(std::slice::from_ref(&app)), &snap(std::slice::from_ref(&app))).warnings[0]
        .contains("Still installed: Contoso Player"));
}

// ---------------------------------------------------------------- Checking the PC

#[test]
fn one_mild_sign_is_worth_knowing_and_two_deserve_a_look() {
    let task = |command: &str, hidden: &str| item("task", r"\x", "x", &[("command", command), ("hidden", hidden)]);
    let level = |i: Item| look(&snap(&[i]), None, &Marks::new()).findings[0].level;
    assert_eq!(level(task(r"wscript.exe C:\a.js", "False")), Level::Notice);
    assert_eq!(level(task(r"wscript.exe C:\a.js", "True")), Level::High);
    assert_eq!(level(task(r"C:\Users\Public\a.exe", "False")), Level::High);
    assert_eq!(level(task("component {1}", "False")), Level::Info);
    assert_eq!(level(item("hijack", "h", "Shell", &[("value", "explorer.exe")])), Level::Info);
    assert_eq!(level(item("hijack", "h", "Shell", &[("value", r"explorer.exe, C:\x.exe")])), Level::High);
}
#[test]
fn ordinary_entries_are_counted_and_news_is_separate() {
    let items: Vec<Item> = (0..5).map(|n| item("path", &n.to_string(), &format!(r"C:\{n}"), &[])).collect();
    let r = look(&snap(&items), None, &Marks::new());
    assert_eq!((r.findings.len(), r.findings[0].name.as_str()), (1, "5 entries"));
    assert!(r.intro().contains("isn't proof that this PC is clean") && r.intro().contains("first check"));
    let r = look(&snap(&items), Some(&snap(&items[1..])), &Marks::new());
    assert_eq!(keys(&r), ["new", "other"]);
    assert_eq!(r.findings[0].status, "new since the last check");
}
#[test]
fn many_unknown_certificates_become_one_line() {
    let cert = |n: usize| item("cert", &n.to_string(), &format!("Root {n}"), &[("thumbprint", &format!("{n:040X}"))]);
    let count = |n: usize| {
        look(&snap(&(1..=n).map(cert).collect::<Vec<_>>()), None, &Marks::new()).findings.iter().filter(|f| f.level == Level::High).count()
    };
    assert_eq!((count(3), count(30)), (3, 1));
}
#[test]
fn known_things_return_when_they_change() {
    let dir = Temp::new("marks");
    let store = Store::new(&dir.0);
    let task = |command: &str| snap(&[item("task", r"\x", "x", &[("command", command)])]);
    let f = look(&task("wscript.exe a.js"), None, &Marks::new()).findings.remove(0);
    store.set_known(&f, true).unwrap();
    let r = look(&task("wscript.exe a.js"), None, &store.marks().unwrap());
    assert_eq!(keys(&r), ["known"]);
    let r = look(&task("wscript.exe b.js"), None, &store.marks().unwrap());
    assert!(!r.findings[0].familiar && r.findings[0].note.contains("has changed since then"));
    store.set_known(&f, false).unwrap();
    assert!(store.marks().unwrap().is_empty());
    fs::write(dir.0.join("known.json"), "{").unwrap();
    assert!(store.marks().is_err());
}

// ---------------------------------------------------------------- Showing and sharing

#[test]
fn text_from_other_programs_cannot_become_code() {
    let bad = "<img src=x onerror=alert(1)>\"\u{1b}[31m{{body}}";
    let page = report(&diff(&snap(&[]), &snap(&[item("startup", bad, bad, &[("command", bad)])])));
    assert!(!page.contains("<img") && !page.contains('\u{1b}') && page.contains("&lt;img"));
}
#[test]
fn every_place_has_an_explanation() {
    for a in AREAS {
        assert!([a.label, a.what, a.why, a.undo].iter().all(|t| !t.is_empty()), "{}", a.key);
    }
}
#[test]
fn a_shared_copy_hides_names_and_long_lists() {
    let r = diff(&snap(&[]), &snap(&[item("startup", "x", "x", &[("command", r"C:\Users\Zebediah\AppData\Roaming\x.exe")])]));
    let text = share_text(&r);
    assert!(text.contains(r"C:\Users\[user]\AppData") && !text.contains("Zebediah"), "{text}");
    let text = share_text(&look(&snap(&[item("program", "p", "Secret Hobby App", &[])]), None, &Marks::new()));
    assert!(text.contains("1 entry") && !text.contains("Secret Hobby"), "{text}");
}
#[test]
fn actions_open_only_fitting_places() {
    let label = |f: &Finding| actions(f).iter().map(|a| a.label).collect::<Vec<_>>().join(", ");
    assert_eq!(label(&only(item("startup", "x", "Notes", &[("command", &notepad())]))), "Open Startup apps, Show file, Look it up online");
    let network = only(item("startup", "x", "1", &[("command", r"\\server\share\a.exe")]));
    assert!(!label(&network).contains("Show file"));
    let service = actions(&only(item("service", "Foo", "Foo {11111111-2222-3333-4444-555555555555}", &[("command", r"C:\x\foo.exe")])));
    assert_eq!(service.last().unwrap().target, "https://duckduckgo.com/?q=Foo%20foo.exe%20Windows");
}

// ---------------------------------------------------------------- Saving

#[test]
fn saved_installs_are_found_and_bad_files_refused() {
    let dir = Temp::new("store");
    let store = Store::new(&dir.0);
    let s = with(snap(&[]), "setup.exe", "Contoso Player", "", "");
    store.save_snapshot(&store.part("setup-20260101-101010", "before"), &s).unwrap();
    let list = store.installs();
    assert_eq!((list[0].title.as_str(), list[0].unfinished), ("Contoso Player", true));
    assert_eq!(load(&store.part("setup-20260101-101010", "before")).unwrap().installer.unwrap().file, "setup.exe");
    fs::write(dir.0.join("x.json"), "{}").unwrap();
    assert!(load(&dir.0.join("x.json")).unwrap_err().contains("not a Residue snapshot"));
    let other = Temp::new("store2");
    assert_eq!(Store::new(&other.0).bring_in(&dir.0).unwrap(), 1);
    store.forget_install("setup-20260101-101010").unwrap();
    assert!(store.installs().is_empty());
    assert!(store.forget_install(r"..\x").is_err() && !is_plain_name("a/b") && is_plain_name("vlc-3.0"));
    assert!(new_name(r"C:\x\My Setup (1).exe").starts_with("My-Setup-1-"));
}
