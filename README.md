# Residue

**See what a program really changed on your Windows PC, in plain words.**

Installers do more than copy files. They can add startup programs, background services, scheduled tasks, firewall openings, browser extensions, even antivirus exceptions. Residue takes a snapshot before and after, then explains every difference: what it is, why it matters and how to undo it.

Residue only reads your system. It never changes, removes or uploads anything. It starts only the installer you choose, and opens a Windows page, folder or web search only when you press its button.

## Use it

You need Windows 10 or 11. There is nothing to install. Download the ZIP from the [latest release](https://github.com/ArjavJain07/residue/releases/latest) and extract it.

### In a window

Open **Residue App** in the extracted folder and choose an installer. Residue does the rest and shows you the result. Later, the start page can also show what a program left behind after you uninstalled it.

![The Residue window with invented data. Under "Look closely" it explains a hidden scheduled task, how it is linked to Free Video Converter, and how to turn it off.](docs/app.png)

Windows may warn you, because Residue comes from the internet and isn't digitally signed. Both the window and the tool behind it are scripts you can read before you open them.

**Nothing to install?** Choose **Check my PC**. Residue explains what starts by itself or weakens protection right now, with anything unusual at the top. The next check also shows what is new since the last one.

Open a result to act on it. Buttons take you to the right page in Windows, show the file in its folder, or look the name up online. That last one opens your browser and searches DuckDuckGo; hold the mouse over it to see the exact words first. If you recognise something, choose **I know this one**, and later checks stop pointing it out.

### With commands

Open PowerShell in the extracted folder, and give Residue the installer you want to run:

```powershell
.\residue.cmd watch C:\Users\you\Downloads\setup.exe
```

Type the `.cmd` ending, too. Without it, Windows may refuse to run the script.

Residue takes a snapshot and starts the installer. Finish installing, return to PowerShell and press Enter.

A report opens in your browser. This one is [made from invented data](docs/example-report.html):

![Example report for a free video converter. "Look closely": a hidden scheduled task that runs a PowerShell script, and an antivirus exception. "Worth knowing": a startup program and a firewall opening. "Usually harmless": the program itself. "Changed at the same time": two changes with no clear link to the converter.](docs/example-report.png)

Windows changes things by itself, too. Residue links changes to your installer by name, maker, signature and folder, and lists the others separately. Anything that deserves a close look stays at the top, linked or not.

For well-known names, such as Windows' own `BITS` service, Residue adds a short explanation, but only if the file's signature fits the name. The explanations are in [names.txt](names.txt).

To see everything, open PowerShell as administrator first. Without it, Residue can't read antivirus exceptions and tells you so. The installer then starts with administrator rights, too.

For an app from the Microsoft Store, or anything else that isn't an installer file, do it in two steps. Run `.\residue.cmd before`, make your change, then run `.\residue.cmd after`.

### Check your PC as it is

```powershell
.\residue.cmd check
```

It takes a minute or two. "Look closely" is for strong warning signs, such as a program that runs from a temporary folder, or several mild ones together. "Worth knowing" is for a single mild sign that many honest programs show, too, such as a missing signature. Everything else is counted, and the report has all the names. Residue verifies the parts of Windows by their signature, not by their name.

If you recognise something, mark it with `.\residue.cmd know NAME`. Later checks list it under "You know these". Residue points it out again if its details or maker change, or the contents of a file that nobody signed. `.\residue.cmd know` lists your marks, and `.\residue.cmd forget NAME` removes one.

An empty "Look closely" list isn't proof that a PC is clean.

### After you uninstall it

Uninstallers often leave things behind. If Residue watched the install, it can show you what is still there:

```powershell
.\residue.cmd leftovers setup
```

Use part of the installer's file name. Restart first, because some things are removed only then. Residue lists what the install changed that is still so, linked entries that appeared later, and the program's folder if it can tell where that is. It explains how to remove each one but never removes anything itself.

### Ask for help with a result

Don't post the full report. It can contain your user name and folder names. Choose **Make a copy to share** in the window, or run this with part of the installer's file name:

```powershell
.\residue.cmd share setup
```

You get a text file you can paste into a forum or an [issue](https://github.com/ArjavJain07/residue/issues). User names, the PC name, account numbers, email addresses and personal folder names are replaced. Program names, network addresses and everything else a helper needs stay. **Read it before you post it,** because Residue can't recognise every private detail.

## What it checks

| Place | Examples |
|-------|----------|
| Things that start by themselves | Startup entries, scheduled tasks, services, drivers, WMI event triggers |
| Swapped files | A program, script or library that runs by itself and now has different contents |
| Windows start-up settings | Winlogon, AppInit, debugger replacements, LSA packages, BootExecute |
| Protection | Defender exceptions and real-time protection, firewall openings, trusted root certificates |
| Network | Hosts file, proxy, DNS servers |
| File Explorer | Right-click menu items, Properties pages, drag-and-drop and icon add-ons |
| Browsers | Chrome, Edge, Brave and Firefox extensions, and extensions forced by policy |
| App packages | Microsoft Store and similar apps, what they start when you sign in, and the menu items they add, including the newer Windows 11 ones |
| The rest | PATH folders, installed programs |

## For experienced users

- `.\residue.cmd after -Json` and `.\residue.cmd compare a.json b.json -Json` print structured results for scripts.
- `.\residue.cmd leftovers -Name NAME -Json` compares three states: before the install, after it, and now.
- `.\residue.cmd check -Json` prints the check for scripts, so you can compare many PCs or run it on a schedule.
- `.\residue.cmd show` lists the current state without comparing.
- `.\residue.cmd watch setup.exe "/S" -Json` passes options to the installer and doesn't wait for a key press. It waits only for the installer's own process, not for others it may leave running.
- `-Deep` fingerprints whole files. The default looks at size, date, and the first and last 64 KB, which is much faster but can miss a careful forgery.
- `-Share` with `watch`, `check`, `after`, `leftovers` or `compare` also makes the copy for sharing.
- `-Name` keeps several baselines apart, and `-Folder` stores them elsewhere, for example outside a test virtual machine.
- Findings carry MITRE ATT&CK technique IDs, and new or changed programs are checked for a valid signature.
- All the work happens in one readable script, [residue.ps1](residue.ps1), for Windows PowerShell 5.1 and PowerShell 7. The window is [app.ps1](app.ps1).

## What it can't do

- **It doesn't decide what is malware.** "Look closely" means unusual, not bad. "Usually harmless" isn't a guarantee.
- **It isn't a safe way to run something you distrust.** The program really runs. Use a virtual machine for that.
- **It doesn't track ordinary files.** It checks the files that run by themselves, not everything on the disk.
- **It doesn't find every leftover.** Settings in the registry and personal folders such as AppData aren't tracked.
- **Malware with administrator rights can hide** from any tool that runs on the same PC.
- **A link is a clue, not proof.** Names can be faked, and an honest program may use a name Residue doesn't recognise.

For a deeper look at one moment in time, use Microsoft's [Autoruns](https://learn.microsoft.com/sysinternals/downloads/autoruns).

## Privacy

Snapshots and reports stay in the `snapshots` folder. They can contain your user name and the programs you use, so don't post them. [Make a copy to share](#ask-for-help-with-a-result) instead.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md). Clearer explanations are as welcome as code.

## License

[MIT](LICENSE)
