//! What each place means, in plain words.

use crate::model::Level;

pub struct Area {
    pub key: &'static str,
    /// How much attention something NEW here deserves before looking at the details.
    pub level: Level,
    pub label: &'static str,
    /// MITRE ATT&CK technique, if attackers are known to use this place.
    pub attack: &'static str,
    pub what: &'static str,
    pub why: &'static str,
    pub undo: &'static str,
}

/// In the order in which people see them.
pub const AREAS: &[Area] = &[
    Area {
        key: "startup",
        level: Level::Notice,
        label: "Starts when you sign in",
        attack: "T1547.001",
        what: "This program runs by itself every time you sign in to Windows.",
        why: "Many normal apps do this. Malware does it too, because it brings the malware back after a restart.",
        undo: "Open Task Manager, choose Startup apps, select it and choose Disable.",
    },
    Area {
        key: "task",
        level: Level::Notice,
        label: "Scheduled task",
        attack: "T1053.005",
        what: "Windows runs this command by itself at set times or when something happens.",
        why: "Updaters use tasks. So does software that wants to keep running without being noticed.",
        undo: "Open Task Scheduler, find the task by its path, right-click it and choose Disable.",
    },
    Area {
        key: "service",
        level: Level::Notice,
        label: "Background service",
        attack: "T1543.003",
        what: "A program that Windows runs in the background, often with more power than your own account.",
        why: "A service can run before anyone signs in, and it has no window you would notice.",
        undo: "Uninstall the program it belongs to. To pause it, open Services and set its startup type to Disabled.",
    },
    Area {
        key: "driver",
        level: Level::Notice,
        label: "Driver",
        attack: "T1543.003",
        what: "Code that runs inside the core of Windows.",
        why: "Drivers have full control of the PC. Hardware, VPNs, antivirus and game anti-cheat install them. Little else should.",
        undo: "Uninstall the program or device it belongs to. Do not delete driver files by hand.",
    },
    Area {
        key: "explorer",
        level: Level::Notice,
        label: "File Explorer add-on",
        attack: "",
        what: "It adds something to File Explorer, such as a right-click menu item, a page in Properties or a small mark on icons.",
        why: "Archive tools, editors and cloud storage do this. Add-ons that are libraries run inside File Explorer, so a bad one can slow it down, crash it or see the files you open.",
        undo: "Turn it off in the settings of the program it belongs to, or uninstall that program.",
    },
    Area {
        key: "file",
        level: Level::Notice,
        label: "File that runs by itself",
        attack: "T1554",
        what: "The file kept its name and place, but its contents are different now.",
        why: "Updates do this all the time. Malware can do it too, because nothing new appears in any startup list.",
        undo: "If you did not expect an update, scan the file with your antivirus. Reinstalling its program from the official site restores the original.",
    },
    Area {
        key: "wmi",
        level: Level::High,
        label: "Hidden event trigger (WMI)",
        attack: "T1546.003",
        what: "An instruction stored inside Windows that runs when a chosen event happens.",
        why: "It appears in none of the usual startup lists, so attackers like it. Ordinary apps rarely need one.",
        undo: "Find out which program made it before removing it. Autoruns from Microsoft shows it on its WMI tab.",
    },
    Area {
        key: "hijack",
        level: Level::High,
        label: "Windows start-up setting",
        attack: "T1547.004",
        what: "A setting that makes Windows load or start something in place of, or together with, its own parts.",
        why: "Few normal programs touch these settings, and a bad value can stop Windows from starting properly.",
        undo: "Search for the exact setting name first. If you did not expect it, ask someone experienced before editing it.",
    },
    Area {
        key: "defender",
        level: Level::High,
        label: "Antivirus exception",
        attack: "T1562.001",
        what: "Microsoft Defender protects this PC less than before: it skips this item, or a protection is off.",
        why: "Anything Defender skips can run unchecked. An installer should not need this.",
        undo: "Open Windows Security, Virus & threat protection, Manage settings. Exceptions are under Exclusions.",
    },
    Area {
        key: "cert",
        level: Level::High,
        label: "Trusted root certificate",
        attack: "T1553.004",
        what: "Your PC now trusts everything this certificate signs, which can include websites and programs.",
        why: "Its owner could imitate secure websites to you. Some antivirus, work and developer tools add one. Windows also adds well-known ones by itself.",
        undo: "Search for the certificate name. To remove it, open \"Manage computer certificates\" (or \"Manage user certificates\"), Trusted Root Certification Authorities.",
    },
    Area {
        key: "hosts",
        level: Level::High,
        label: "Website redirect (hosts file)",
        attack: "",
        what: "Your PC now uses this fixed address for the site instead of looking it up.",
        why: "It can block a site or silently send you to a fake one. Developers and ad blockers use it on purpose.",
        undo: "Open C:\\Windows\\System32\\drivers\\etc\\hosts in Notepad as administrator and delete the line.",
    },
    Area {
        key: "proxy",
        level: Level::High,
        label: "Proxy setting",
        attack: "T1090",
        what: "Your web traffic can now go through another program or computer first.",
        why: "Whoever runs the proxy can see which sites you visit, and may change what you receive.",
        undo: "Open Settings, Network & internet, Proxy, and turn it off.",
    },
    Area {
        key: "dns",
        level: Level::High,
        label: "DNS server",
        attack: "",
        what: "A different server now tells your PC where websites are.",
        why: "It sees the site names you look up, and could send you to the wrong place. VPNs and privacy tools change this on purpose.",
        undo: "Open Settings, Network & internet, your connection, and set DNS to Automatic.",
    },
    Area {
        key: "extension",
        level: Level::Notice,
        label: "Browser extension",
        attack: "T1176",
        what: "An add-on inside your web browser.",
        why: "Depending on its permissions, it may read and change the pages you visit.",
        undo: "Open the extensions page of your browser and remove it.",
    },
    Area {
        key: "firewall",
        level: Level::Notice,
        label: "Firewall opening",
        attack: "T1562.004",
        what: "Other devices on the network may now connect to this program.",
        why: "Games, file sharing and servers need this. Most other apps do not.",
        undo: "Open Windows Defender Firewall with Advanced Security, Inbound Rules, and disable the rule.",
    },
    Area {
        key: "path",
        level: Level::Info,
        label: "Command search folder (PATH)",
        attack: "T1574.007",
        what: "Windows now also looks in this folder when a command is typed or a program starts another one.",
        why: "Developer tools add these. It is mainly a risk if other people can write to the folder.",
        undo: "Search Start for \"environment variables\" and edit Path.",
    },
    Area {
        key: "program",
        level: Level::Info,
        label: "Installed program",
        attack: "",
        what: "It appears in the list of installed apps.",
        why: "This is normal. Check that you recognise every new name, because some installers add extra software.",
        undo: "Open Settings, Apps, and uninstall it.",
    },
    Area {
        key: "app",
        level: Level::Info,
        label: "App package",
        attack: "",
        what: "An app from the Microsoft Store, or one that was installed the same way.",
        why: "Many of these run with limited access to your PC. Some have full access, like ordinary programs.",
        undo: "Open Settings, Apps, and uninstall it.",
    },
];

/// Snapshots are files, and files can be edited. An unknown area must not stop the program.
static UNKNOWN: Area = Area {
    key: "",
    level: Level::Notice,
    label: "Unknown entry",
    attack: "",
    what: "This version of Residue does not know this kind of entry.",
    why: "",
    undo: "",
};

pub fn area(key: &str) -> &'static Area {
    AREAS.iter().find(|a| a.key == key).unwrap_or(&UNKNOWN)
}
pub fn order(key: &str) -> usize {
    AREAS.iter().position(|a| a.key == key).unwrap_or(AREAS.len())
}

/// "Uninstall the program" is no help once that is done, so leftovers need their own advice.
pub fn leftover_undo(key: &str) -> Option<&'static str> {
    Some(match key {
        "task" => "Open Task Scheduler and find the task by its path. Disable it first. If nothing else misses it, delete it.",
        "service" => "If it is still here after a restart, open Services and set its startup type to Disabled. Deleting a service is for experienced users.",
        "driver" => "Restart first. Another program may use the same driver, so do not delete it by hand. Its maker may offer a cleanup tool.",
        "explorer" => "Restart first. If it is still here, installing the program again and then uninstalling it often clears it.",
        "file" => "This file belongs to something that was here before the install. Reinstalling or updating that program restores it.",
        "firewall" => "Open Windows Defender Firewall with Advanced Security, Inbound Rules, and delete the rule.",
        "program" => "Open Settings, Apps, and uninstall it, unless another program needs it. Shared parts such as runtimes are often kept on purpose.",
        _ => return None,
    })
}
