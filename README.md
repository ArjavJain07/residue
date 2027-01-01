# Residue

**See what a program really changed on your Windows PC, in plain words.**

Installers do more than copy files. They can add startup programs, background services, scheduled tasks, firewall openings, browser extensions, even antivirus exceptions. Residue compares your PC before and after, then explains every difference: what it is, why it matters and how to undo it.

![The Residue window after a check. A field of small squares stands for everything it read, and the few that stand out are coloured. Beside it, one entry is open and explained.](docs/app.png)

Residue only reads your system. It never changes or removes anything, and it sends nothing anywhere. It starts only the installer you choose, and opens a Windows page, folder or web search only when you press its button.

## Get it

You need Windows 10 or 11. From the [latest release](https://github.com/ArjavJain07/residue/releases/latest), take one of these:

- **`residue-…-setup.exe`** installs Residue for your account. It needs no administrator rights, and you can uninstall it like any other program.
- **`residue-…-portable.zip`** runs without installing. It also holds `residue.exe`, the command line version.

Windows may warn you that the publisher is unknown, because Residue isn't digitally signed. You can check that a file was built by GitHub from the source you see here, with [GitHub's command line tool](https://cli.github.com):

```powershell
gh attestation verify residue-1.0.0-setup.exe --repo ArjavJain07/residue
```

## Use it

**Check my PC** explains what starts by itself or weakens protection right now, with anything unusual at the top. Every square in the picture is one entry Residue read, and the coloured ones are those to look at. The next check also shows what is new since the last one.

**Drop an installer on the window** to watch it. Residue notes what is on your PC, opens the installer, and shows you what is different once you have finished.

**Leftovers**, beside a saved install, shows what a program left behind after you uninstalled it. Restart first, because some things are removed only then.

Open a result to act on it. Buttons take you to the right page in Windows, show the file in its folder, or look the name up online. That last one opens your browser and searches DuckDuckGo; hold the mouse over it to see the exact words first. If you recognise something, choose **I know this one**, and later checks stop pointing it out until something about it changes.

Windows changes things by itself, too. Residue links changes to your installer by name, maker, signature and folder, and lists the others separately. Anything that deserves a close look stays at the top, linked or not.

To see everything, choose **Restart as administrator** in the settings. Without it, Windows hides a few things, such as antivirus exceptions, and Residue tells you so. An installer you start from there gets administrator rights, too.

### Ask for help with a result

Don't post the full report. It can contain your user name and folder names. Choose **Make a copy to share** instead. User names, the PC name, account numbers, email addresses and personal folder names are replaced. Program names, network addresses and everything else a helper needs stay. **Read it before you post it,** because Residue can't recognise every private detail.

### Coming from an older version?

Open the settings and choose the folder of the old version. Residue copies the installs it watched and the things you marked as known.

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

For well-known names, such as Windows' own `BITS` service, Residue adds a short explanation, but only if the file's signature fits the name. The explanations are in [names.txt](crates/core/names.txt).

## For experienced users

`residue.exe` in the portable ZIP does the same without a window:

```powershell
.\residue.exe check
```

```powershell
.\residue.exe watch C:\Downloads\setup.exe --args "/S" --no-prompt --json
```

- `check`, `watch`, `leftovers`, `share`, `know` and `forget` match the buttons. `residue help` lists everything.
- `before` and `after` are for changes that don't come from an installer file, such as an app from the Microsoft Store.
- `--json` prints structured results, so you can compare many PCs or run a check on a schedule.
- `--deep` fingerprints whole files. The default looks at size, date, and the first and last 64 KB, which is much faster but can miss a careful forgery.
- `--folder` keeps snapshots elsewhere, for example outside a test virtual machine.
- Findings carry MITRE ATT&CK technique IDs, and programs are checked for a valid signature.

## What it can't do

- **It doesn't decide what is malware.** "Look closely" means unusual, not bad. "Usually harmless" isn't a guarantee, and an empty "Look closely" list isn't proof that a PC is clean.
- **It isn't a safe way to run something you distrust.** The program really runs. Use a virtual machine for that.
- **It doesn't track ordinary files.** It checks the files that run by themselves, not everything on the disk.
- **It doesn't find every leftover.** Settings in the registry and personal folders such as AppData aren't tracked.
- **Malware with administrator rights can hide** from any tool that runs on the same PC.
- **A link is a clue, not proof.** Names can be faked, and an honest program may use a name Residue doesn't recognise.

For a deeper look at one moment in time, use Microsoft's [Autoruns](https://learn.microsoft.com/sysinternals/downloads/autoruns).

## Privacy

Snapshots and reports stay in `%LOCALAPPDATA%\Residue Snapshots`, also after you uninstall Residue. Delete that folder if you no longer want them. They can contain your user name and the programs you use, so don't post them. [Make a copy to share](#ask-for-help-with-a-result) instead. Residue has no account, no statistics and no automatic updates.

To check a signature whose authority your PC doesn't know yet, Windows itself may ask Microsoft's servers, as it does for any program you open.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md). Residue is written in Rust, and its window uses [Tauri](https://tauri.app). Clearer explanations are as welcome as code.

## License

[MIT](LICENSE)
