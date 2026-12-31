# Residue

**See what a program really changed on your Windows PC, in plain words.**

Installers do more than copy files. They can add startup programs, background services, scheduled tasks, firewall openings, browser extensions, even antivirus exceptions. Residue takes a snapshot before and after, then explains every difference: what it is, why it matters and how to undo it.

It only reads. It never changes, removes or uploads anything.

## Use it

You need Windows 10 or 11. There is nothing to install. Download this repository, open PowerShell in its folder, and run:

```powershell
.\residue before
```

Install your program. Then run:

```powershell
.\residue after
```

A report opens in your browser. `docs/example-report.html` shows one made from invented data. In short, it looks like this:

```
LOOK CLOSELY (2)
  Scheduled task, added: VideoConverter\Sync
      ! It runs from a temporary or shared folder, where installed programs do not normally live.
      ! It uses powershell.exe, a Windows tool that can run other code. What matters is the rest of the command.
      ! The task is marked as hidden, so Task Scheduler does not show it by default.
  Antivirus exception, added: C:\Users\Public

WORTH KNOWING (3)
  Starts when you sign in, added: VideoConverterTray
      signed by Microsoft Windows
```

To see everything, run both steps as administrator. Without it, Residue can't read antivirus exceptions and tells you so.

## What it checks

| Place | Examples |
|-------|----------|
| Things that start by themselves | Startup entries, scheduled tasks, services, drivers, WMI event triggers |
| Windows start-up settings | Winlogon, AppInit, debugger replacements, LSA packages, BootExecute |
| Protection | Defender exceptions and real-time protection, firewall openings, trusted root certificates |
| Network | Hosts file, proxy, DNS servers |
| Browsers | Chrome, Edge, Brave and Firefox extensions, and extensions forced by policy |
| The rest | PATH folders, installed programs |

## For experienced users

- `.\residue after -Json` and `.\residue compare a.json b.json -Json` print structured results for scripts.
- `.\residue show` lists the current state without comparing.
- `-Name` keeps several baselines apart, and `-Folder` stores them elsewhere, for example outside a test virtual machine.
- Findings carry MITRE ATT&CK technique IDs, and new or changed programs are checked for a valid signature.
- Everything is one readable script, [residue.ps1](residue.ps1), for Windows PowerShell 5.1 and PowerShell 7.

## What it can't do

- **It doesn't decide what is malware.** "Look closely" means unusual, not bad. "Usually harmless" isn't a guarantee.
- **It isn't a safe way to run something you distrust.** The program really runs. Use a virtual machine for that.
- **It doesn't track ordinary files**, and it won't notice a program file being replaced if its settings stay the same.
- **Malware with administrator rights can hide** from any tool that runs on the same PC.
- Windows and other programs change things too, so unrelated changes can show up.

For a deeper look at one moment in time, use Microsoft's [Autoruns](https://learn.microsoft.com/sysinternals/downloads/autoruns).

## Privacy

Snapshots and reports stay in the `snapshots` folder. They can contain your user name and the programs you use, so read them before sharing.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md). Clearer explanations are as welcome as code.

## License

[MIT](LICENSE)
