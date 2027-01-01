# Contributing to Residue

- `crates/core` does all the reading, comparing and explaining.
- `crates/cli` is the command line version, `residue.exe`.
- `app` is the window: a little Rust in `app/src`, and plain HTML, CSS and JavaScript in `app/ui`, with nothing to install or build.

You need [Rust](https://rust-lang.org/tools/install/) and, for the window test, Node 22 or newer. Run the tests:

```powershell
cargo test
```

```powershell
cargo build; node app\tests\window.mjs target\debug\residue-app.exe
```

The second one opens the real window and uses it. Add `--pictures FOLDER` to look at every screen, and `--dark` for the dark ones.

`tests\live.ps1`, `installer.ps1`, `window.ps1` and `setup.ps1` change the PC they run on, so use them only on a throwaway machine. `live.ps1` runs for every pull request. The others run on GitHub's temporary machines when you start the **Real installers** workflow from the Actions tab.

## Explain a name

This is a good first contribution, and it needs no code. If Residue showed you a name you had to look up, add a line to [names.txt](crates/core/names.txt). The top of that file explains the format. Find out what the name does from its maker's own website, and mention that page in your pull request. The tests check the format.

## Add a place to check

1. Write a reader in `crates/core/src/read` that returns entries. The `id` must stay the same between two runs.
2. Add it to the list of readers, and add its label, explanation and undo steps to `areas.rs`.
3. Add a test that uses made-up input.

If something can't be read, report the error, or a skipped entry when only one failed. Residue must never say "removed" when the truth is "couldn't look".

## Rules

- Residue only reads the system. It never fixes or deletes anything for people.
- No network requests. Think twice before adding a dependency.
- Write for someone who has never opened Task Scheduler. Say what a thing is before saying it can be risky, and don't call something malicious.
- Names and commands come from other programs. In the window, put them in with `textContent`, never as markup.
- Colour in the window means that something deserves attention. Everything else stays black, white and grey.
- Never commit a real snapshot or a picture of a real PC. Use made-up examples.

## Make a release

Set the version in `Cargo.toml`, write `docs/release-notes.md`, and push a tag such as `v1.0.0`. GitHub builds the files, tests the setup, and prepares a draft release. Somebody then reads it and publishes it.
