<img src="docs/assets/bavel-logo.png" alt="Bavel logo" width="96">

# Bavel

Bavel fixes text typed in the wrong keyboard layout. You meant to type `שלום`, the layout was English, and the screen shows `akuo`. Select it, press F1, and it becomes `שלום`. With nothing selected, Bavel converts the whole line. Then it switches the window to the language you were typing in, so you can keep going.

It works in both directions and on mixed text: Hebrew typed on the English layout becomes Hebrew, English typed on the Hebrew layout becomes English, each character by the key that was pressed.

If you know הפוך על הפוך (LangOver), this is a similar tool, written from scratch in Rust as open source. It is not affiliated with LangOver.

Bavel runs on Windows 10 and 11. It is one small `.exe` with no runtime, needs no admin rights, never goes online, and the tray menu and settings are in Hebrew.

## Install

Download `Bavel-Setup-<version>.exe` from [Releases](https://github.com/motcke/bavel/releases) and run it. It installs for your user only, to `%LOCALAPPDATA%\Programs\Bavel\`, adds a Start menu shortcut and turns on start with Windows (you can untick it). To remove Bavel, use Apps in Windows Settings.

The installer is not code-signed, so SmartScreen may warn on the first run: choose "More info", then "Run anyway".

Prefer no installer? Each release also has a bare `bavel.exe`. Put it anywhere and run it.

## Use

1. Type, notice that the layout was wrong.
2. Select the wrong text, or leave the caret anywhere on the line.
3. Press the hotkey (F1 by default).

| What you have | What Bavel does |
|---|---|
| A selection | Converts the selection only |
| No selection | Converts the whole visual line the caret is on |
| Mixed text, such as `hello שלום` | Converts each part to the other layout: `יקךךם akuo` |
| Acronyms inside Hebrew, such as `שלום USA` | Keeps them: `akuo USA` |
| Text typed with Caps Lock on, such as `AKUO` | Converts it as lowercase: `שלום` |

Afterwards the text is not selected and the caret is at its end. Ctrl+Z in the application undoes the conversion. Your clipboard is restored afterwards, images and files included, and the temporary text stays out of Win+V history and clipboard managers.

### Hotkeys

The hotkey is a single key with no modifiers: F1 to F12, Insert, Pause or Scroll Lock. Change it from the tray menu. If another program already holds the key, Bavel says so and asks for another.

### Where Bavel does nothing

| Window | Why |
|---|---|
| Terminals (Windows Terminal, cmd, mintty) | Ctrl+C would stop the running program |
| A program running as administrator | Windows blocks keys sent to it from a normal program |
| Password fields | Nothing can be copied from them |

In VS Code, with nothing selected, Ctrl+C copies the whole line, so Bavel adds a converted copy next to it. Turn off `editor.emptySelectionClipboard` in VS Code to avoid this.

### Tray menu and settings

Click the tray icon (left or right) for the menu: settings, on/off, change hotkey, start with Windows, open the settings file, reload settings, about, exit.

The settings live in `%APPDATA%\Bavel\config.toml`. The settings window ("הגדרות...") edits every value: hotkey, which two languages to use, whether to switch the layout after converting, wait times, log level and log folder.

### Command line

```sh
bavel                  # tray app
bavel --dump-map       # print what each key types in both layouts
bavel --report [days]  # summary of the events files: presses per app and outcome, times, problems
bavel probe            # measure UI Automation timings, one row per press in probe.csv
bavel --uninstall      # remove the start-with-Windows value and the settings folder
```

### Logs and privacy

Bavel writes `bavel-<computer>.log` and `events-<computer>.jsonl` next to the settings, or in `log_folder` if you set one. The events file records one line per press: the app, the outcome and how long each step took. It never holds the text you converted, only its length. `diagnostics = false` turns it off. The log holds text only at `log_level = "trace"`.

## Build from source

You need Rust (the version is pinned in `rust-toolchain.toml`) and the MSVC build tools with the Windows SDK.

```sh
cargo build --release -p bavel   # target/release/bavel.exe
cargo test --workspace           # unit tests, test vectors, Windows layout tests
cargo test -p bavel-core         # the conversion engine alone, on any OS
```

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php). After the release build:

```sh
iscc /DAppVersion=1.1.1 installer/bavel.iss   # target/installer/Bavel-Setup-1.1.1.exe
```

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` runs `.github/workflows/release.yml`, which builds both files and attaches them to a GitHub release.

### Simulation tests

`bavel-sim` drives real windows on the desktop: it types text, presses the hotkey and reads back the result. It runs Bavel with its own settings folder and F10 as the hotkey, so it does not touch an installed copy. Keep the machine unlocked and leave the keyboard and mouse alone while it runs.

```sh
cargo build -p bavel -p bavel-sim
target/debug/bavel-sim.exe            # all scenarios; report in docs/acceptance/
target/debug/bavel-sim.exe notepad    # scenarios whose name contains "notepad"
```

### Code layout

| Crate | Content |
|---|---|
| `crates/bavel-core` | Conversion engine. No Win32, runs on any OS |
| `crates/bavel-win` | Layouts, focus, clipboard, input, layout switch, UI Automation probe |
| `crates/bavel` | The tray app and the command-line modes |
| `crates/bavel-sim` | Desktop simulation tests. Not shipped |

The full specification is [SPEC.md](SPEC.md), and the reasons behind each decision are in [docs/decisions.md](docs/decisions.md).

## License

Copyright 2026 Mordechai Alter. Licensed under the [Apache License, Version 2.0](LICENSE).
