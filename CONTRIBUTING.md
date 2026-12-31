# Contributing to Residue

`residue.ps1` does all the reading, comparing and explaining. `app.ps1` is only the window on top of it, so new checks appear there without extra work.

Run the tests with the PowerShell that comes with Windows. No modules are needed.

```powershell
powershell -ExecutionPolicy Bypass -File tests\run.ps1
powershell -ExecutionPolicy Bypass -STA -File tests\app.ps1
```

`-Live` also adds a startup entry, a scheduled task and a hosts line for a moment, then removes them. Use it only on a throwaway machine. It runs automatically for every pull request.

To try real installers on GitHub's temporary machines, start the **Real installers** workflow from the Actions tab.

## Explain a name

This is a good first contribution, and it needs no code. If Residue showed you a name you had to look up, add a line to [names.txt](names.txt). The top of that file explains the format. Find out what the name does from its maker's own website, and mention that page in your pull request. The tests check the format.

## Add a place to check

1. Write a `Read-Something` function in `residue.ps1` that returns `New-Entry area id name @{ details }`. The `id` must stay the same between two runs.
2. Add it to `$Readers`, and add its label, explanation and undo steps to `$Areas`.
3. Add a test that uses made-up input.

If something can't be read, let the error through, or call `Add-Skipped` when only one entry failed. Residue must never report "removed" when the truth is "couldn't look".

## Rules

- Residue only reads the system. It never fixes or deletes anything for people.
- No network requests and no dependencies.
- Write for someone who has never opened Task Scheduler. Say what a thing is before saying it can be risky, and don't call something malicious.
- Keep the scripts in plain ASCII, because Windows PowerShell misreads other characters without a marker.
- Never commit a real snapshot. Use `docs/make-example.ps1` for examples.
