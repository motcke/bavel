# Bavel: functional and technical specification

Bavel is a small Windows tray tool written in Rust. Press one key and text that was typed in the wrong keyboard layout is re-mapped to the right one, for example `akuo` becomes `שלום` and `שלום` becomes `akuo`. Then it switches the active window's layout to the language you are typing in.

One `.exe`, no runtime, no admin rights.

How to read this document:

| Section | Content |
|---|---|
| 1 | Scope |
| 2 | Background: the situation Bavel fixes and how it works |
| 3 | Functional requirements (FR-x.y). The contract |
| 4 | Layout mapping |
| 5 | Architecture and implementation in Rust |
| 6 | Settings, UI, install |
| 7 | Edge cases, performance, tests |
| 8 | Out of scope and v2 |
| A and B | Appendices: decisions, test vectors |
| [docs/](docs/README.md) | Decision record with reasons, acceptance results, measurements |

A Q-number in a requirement names the decision behind it (appendix A). The options and reasons for every decision are in [docs/decisions.md](docs/decisions.md), where decision Dn is Qn here. Read it before changing a requirement.

## 1. Scope

In v1:

- Convert the selected text, when there is a selection.
- Convert the whole current line, when there is no selection.
- Detect the two installed layouts automatically, and switch the active window's layout after converting.
- A user-chosen hotkey.
- Tray icon, settings file, start with Windows.
- A small measurement tool for UI Automation timings, preparing v2 (FR-9).

Not in v1: reversing letter order (`שלום` to `םולש`), upper/lower case swap, translation, web search, auto-correct while typing, terminals (FR-8.1), special handling for VS Code (FR-8.3), UI Automation for reading text (v2).

## 2. Background

The situation Bavel is built for: a person types while looking at the keyboard, not at the screen, and the layout was wrong. They may have typed several sentences that way, switched layouts halfway with Alt+Shift without noticing, and pressed Shift for a capital on a word they thought was English while the layout was Hebrew.

Bavel reads and writes the text through the clipboard, because that is the one method that works in nearly every application (Q20). One press copies the selection, or selects and copies the current line when nothing is selected, converts the text one character at a time with maps built from the installed layouts, pastes the result and restores the clipboard. Then it switches the window to the language of the result.

Two rules guide the requirements below ([docs/decisions.md](docs/decisions.md)):

1. **Faithful to the key.** The right output for a character is what the same physical key produces in the other layout, not what looks plausible on screen.
2. **Fewer edge cases.** A smaller tool that behaves predictably is preferred over special handling for every application.

## 3. Functional requirements

Working name in code and paths: `bavel`.

### FR-1 Hotkey

- **FR-1.1** Default hotkey: F1 (Q1). While Bavel runs, F1 no longer opens help in any application.
- **FR-1.2** The hotkey is a single key with no modifiers (Q2). Allowed: F1 to F12, Insert, Pause, Scroll Lock. Caps Lock and Print Screen were dropped after the FR-1.4 check (Q41).
- **FR-1.3** Register with `RegisterHotKey(hwnd, id, MOD_NOREPEAT, vk)`, so holding the key fires once.
- **FR-1.4** Verify each special key during development and drop it from the allowed list if it cannot be used cleanly:
  - Caps Lock: check whether the Caps Lock state still toggles when the key is registered as a hotkey. If it does, remove Caps Lock from the list. Do not add a keyboard hook to suppress it (Q3: no low-level hook). **Result (2026-12-02):** the state still toggles; removed.
  - Print Screen: on Windows 11 it opens the screen capture tool by default. If registration fails or both fire, the user gets the FR-1.5 message. **Result (2026-12-02):** registration fails on Windows 11; removed.
- **FR-1.5** If registration fails at startup or when changing the key, show a tray notification and open the hotkey dialog. Never fail silently and never crash.
- **FR-1.6** The hotkey dialog captures one key press, shows its name (`F1`, `Pause`), rejects keys outside FR-1.2, checks availability with a trial registration, and saves at once. On failure it keeps the previous key.
- **FR-1.7** Before sending any synthetic key, wait until Ctrl, Alt, Shift and Win are physically released (`GetAsyncKeyState` every 5 ms, up to 1 s). If still down after that, send key-up for them.
- **FR-1.8** A press while a conversion runs is ignored.

### FR-2 Layouts

- **FR-2.1** Read installed layouts with `GetKeyboardLayoutList` at startup and on "Reload settings", and at no other time (Q26). A layout added while Bavel runs is used after a reload or a restart.
- **FR-2.2** The pair is one English layout (primary) and one non-English layout (secondary). English = primary language of the HKL's LANGID is `LANG_ENGLISH`.
- **FR-2.3** Exactly two layouts: use them. More: the secondary layout comes from settings, default the first non-English layout in the list. The primary layout comes from the `primary_layout` setting, default the first English layout in the list (Q25).
- **FR-2.4** If the active layout at the time of the press is a non-English layout other than the configured secondary, use it as the secondary for this press.
- **FR-2.5** No English or no non-English layout installed: the hotkey does nothing and the tray icon shows a warning.
- **FR-2.6** The active layout is read from the thread that owns keyboard focus: `GetGUIThreadInfo(0)` gives `hwndFocus`; fall back to `GetForegroundWindow`; then `GetWindowThreadProcessId`, `GetKeyboardLayout`. Needed for UWP and Chromium windows.
- **FR-2.7** Mapping tables are built once per installed layout at startup and rebuilt only on "Reload settings" (section 4, Q26).

### FR-3 With a selection

- **FR-3.1** Convert only the selected text and replace it.
- **FR-3.2** Detecting a selection: back up the clipboard, record `GetClipboardSequenceNumber`, send Ctrl+C, then continue the moment the sequence number changes (poll every 2 ms, up to `copy_timeout_ms`, default 300). Changed and contains non-empty `CF_UNICODETEXT` means a selection. The clipboard is not cleared first and there are no fixed waits (Q20).
- **FR-3.3** Write the result to the clipboard, send Ctrl+V, wait for the target to read it (5.3 step 11), restore the original clipboard.
- **FR-3.4** After pasting, the text is not selected and the caret is at its end (Q11). Undo is the application's own Ctrl+Z.

### FR-4 Without a selection

- **FR-4.1** If FR-3.2 found no text: send Home, Shift+End, then Ctrl+C again with the same sequence-number wait (Q4). If the copied line ends with a line break (RichEdit selects the paragraph mark), send Shift+Left and copy again; if that is not the line without the break, undo and try Shift+Right; if neither works, keep the original selection (Q37).
- **FR-4.2** Word (`WINWORD.EXE`): Home, Shift+End, then drop the paragraph mark that Word's smart paragraph selection adds; it does not show in the copied text. Send Shift+Left and copy: the same text means the mark was dropped; one character less means there was no mark, so send Shift+Right to undo; a longer text means the step went the other way (right-to-left paragraph), so undo it and try Shift+Right the same way (Q42). Choosing the arrow by the keyboard layout instead would fail in right-to-left paragraphs.
- **FR-4.3** Acrobat and Reader (`Acrobat.exe`, `AcroRd32.exe`): Ctrl+A.
- **FR-4.4** Still no text: do nothing more, restore the clipboard.
- **FR-4.5** Application detection is by process name, not window title.

### FR-5 Conversion

Input: the captured text, the primary map and the secondary map (section 4). Output: a string of the same length in characters, each character mapped one to one or left as is.

Definitions:

- A **primary letter** is a letter the primary layout produces (for US English: `a-z`, `A-Z`). A **secondary letter** is a letter the secondary layout produces and the primary does not (for Hebrew: `א-ת` including final forms). Other characters are non-letters for direction purposes.
- A **word** is a maximal run of characters that are not whitespace.

Rules:

- **FR-5.1 Direction per character** (Q7). A primary letter converts primary to secondary. A secondary letter converts secondary to primary.
- **FR-5.2 Context for non-letters** (Q8). A non-letter takes the direction of, in this order: the nearest letter before it in the same word; the nearest letter after it in the same word; the nearest letter before it anywhere in the text; the nearest letter after it anywhere. No letter at all: secondary to primary. So `שלום .t` gives `akuo ץא`: the `.` belongs to the word `.t`.
- **FR-5.2a Punctuation next to a kept capital** (Q24). A non-letter whose context letter, chosen by FR-5.2, is a capital kept by FR-5.4 rule 1 or 3 is unchanged: `שלום USA.` gives `akuo USA.`, `שלום A,` gives `akuo A,`.
- **FR-5.3 Lookup.** Map the character with the map for its direction. Not in that map but in the other one: only one layout types it, so map it with the other map (Q32; a lone `` ` `` gives `;`). In neither: unchanged. Characters that the same key produces in both layouts (digits, space, `!@#$%^&*-=_+` and others the generation finds) are unchanged.
- **FR-5.4 Uppercase Latin letters** (Q9, Q23). Apply in this order:
  1. A primary uppercase letter followed by a character that is neither a Latin letter nor a space (U+0020) is kept, unless every letter in the text, of any script, is a Latin uppercase letter. This serves the typist on the Hebrew layout who thinks they are on English and presses Shift for a capital: `Hקךךם` gives `Hello`, `Aש` gives `Aa`, `שלום A1` gives `akuo A1`. The rule does not apply to the last character of the text (`שלום A` gives `akuo ש`) or when all letters are capitals (`A1` gives `ש1`). A tab or newline after the capital keeps it.
  2. Caps Lock: if the text has at least 2 letters and every letter in it, of any script, is a Latin uppercase letter, convert all of them as their lowercase keys: `AKUO` gives `שלום`, `HELLO` gives `יקךךם`.
  3. Acronyms: otherwise, a run of 2 or more Latin uppercase letters is kept: `שלום USA` gives `akuo USA`, `akuo NASA` gives `שלום NASA`.
  4. Any other uppercase letter converts as its lowercase key: `Hello World` gives `יקךךם 'םרךג`, `iPhone` gives `ןפיםמק`.
- **FR-5.5** Newlines, tabs and characters with no mapping (emoji, nikud, a third script) are unchanged. Surrogate pairs are never split.
- **FR-5.6** Text length is not limited.

### FR-6 Layout switch after converting

- **FR-6.1** Switch the focused window to the layout of the last letter in the result (Q13). No letter in the result: switch to the opposite of the layout that was active. Always switching to the opposite would be wrong when the layout was already the target one.
- **FR-6.2** Method: `PostMessageW(hwndFocus, WM_INPUTLANGCHANGEREQUEST, 0, hkl)`. Check `GetKeyboardLayout` every 5 ms, up to 50 ms, and continue as soon as it changed (Q30). If unchanged, post to the foreground window. If still unchanged, send the Windows layout hotkey read from `HKCU\Keyboard Layout\Toggle`. No Alt+Shift loop.
- **FR-6.3** Setting `switch_layout_after_convert`, default true.

### FR-7 Tray and lifecycle

- **FR-7.1** Tray icon. A left or a right click opens the menu: settings (the default item), enable/disable, change hotkey, start with Windows, open settings file, reload settings, about, exit (D48).
- **FR-7.2** Different icon when disabled. Tooltip shows the hotkey and the pair, for example `F1 · EN ⇄ HE`.
- **FR-7.3** Single instance through a named mutex (`Local\Bavel.SingleInstance`). A second launch shows "already running" and exits.
- **FR-7.4** No splash, donation, update check or network access.
- **FR-7.5** Optional beep on conversion (`MessageBeep`), off by default.

### FR-8 Applications Bavel does not touch

- **FR-8.1 Terminals** (Q6). If the focused window belongs to Windows Terminal (`WindowsTerminal.exe`, window class `CASCADIA_HOSTING_WINDOW_CLASS`), a console window (class `ConsoleWindowClass`, hosts `conhost.exe` or `OpenConsole.exe`) or `mintty.exe`, Bavel sends no keys and does not touch the clipboard. Reason: Ctrl+C without a selection stops the running process, and pasting does not replace a terminal selection.
- **FR-8.2 Elevated windows** (Q17). Bavel runs as `asInvoker`. If the focused window's process is elevated and Bavel is not (`OpenProcessToken`, `TokenElevation`), do nothing: no keys, no clipboard change, no message. If the elevation cannot be read (`OpenProcess` or `OpenProcessToken` fails), treat the window as elevated and log it (Q31).
- **FR-8.3 VS Code** (Q5). No special handling in v1. Known limitation: with VS Code's default `editor.emptySelectionClipboard: true`, Ctrl+C with no selection copies the whole line, Bavel takes it for a selection, and the paste inserts a converted copy of the line. Turning that setting off avoids it. v2 solves it with UI Automation.

### FR-9 UI Automation measurement tool

v1 does not use UI Automation for conversion (Q20). It ships a measurement mode so v2 can be decided on numbers.

- **FR-9.1** `bavel probe` runs the tray app in probe mode. Each hotkey press runs the measurements below on the focused window instead of converting, and appends one row to `%APPDATA%\Bavel\probe.csv`.
- **FR-9.2** Measured, each with its own time in microseconds and a result: focused element via `IUIAutomation::GetFocusedElement`; `TextPattern` available; `GetSelection` returns a range; selection text; caret line text (`TextPattern2::GetCaretRange` or a degenerate selection expanded with `ExpandToEnclosingUnit(TextUnit_Line)`); for comparison, the time from Ctrl+C to a clipboard sequence change. Also the process name and whether it was the first query to that process.
- **FR-9.3** Each UI Automation call has a timeout of 500 ms; a timeout is recorded, not retried.
- **FR-9.4** The probe never pastes and restores the clipboard after its Ctrl+C.

## 4. Layout mapping

The installed layouts are the source of truth, not a table in the code. The tables in 4.3 and 4.4 are reference data for tests. They were confirmed on 2026-12-02 against US and Hebrew (Standard, 2018) on Windows 11 with `bavel --dump-map`.

### 4.1 Building the maps at runtime

1. Keys to scan: `VK_0` to `VK_9`, `VK_A` to `VK_Z`, `VK_SPACE`, `VK_OEM_1` to `VK_OEM_8`, `VK_OEM_102`, `VK_OEM_PLUS`, `VK_OEM_COMMA`, `VK_OEM_MINUS`, `VK_OEM_PERIOD`.
2. For each key, unshifted and with Shift, call `ToUnicodeEx(vk, scan, state, buf, 4, flags = 0x4, hkl)` once per layout. Flag 0x4 (Windows 10 1607 and later) leaves the kernel keyboard state alone, so no `ActivateKeyboardLayout`. AltGr is not included.
3. A negative return is a dead key: skip it and clear the dead-key state with one more call.
4. Result: `primary_char -> secondary_char` and `secondary_char -> primary_char`. When one character comes from two keys, the first in the scan order wins (unshifted before shifted).
5. Latin letters: the map holds lowercase keys only. Uppercase letters are handled by FR-5.4, because the Hebrew layout produces Latin capitals on Shift and would otherwise map `A` to `A`.
6. Hebrew override, one direction only: `’` (U+2019, what Word turns `'` into) maps to `,` when converting English to Hebrew.
7. Expected results in the Hebrew to English direction, faithful to the key (Q10, Q21): `,` to `'`, `/` to `q`, `;` to `` ` ``, `.` to `/`, `'` to `w`. These should come out of the generation; if the dump differs, add overrides.
8. `bavel --dump-map` prints both maps for the current pair as a table.

### 4.2 Characters that stay the same

Digits, space, and any character the same key produces in both layouts. With US and Hebrew these include `! @ # $ % ^ & * - = _ + \ | " : ? ~` (confirmed by the dump, 4.4).

### 4.3 Reference: US to Hebrew (standard), unshifted

| Key | US | Hebrew |
|---|---|---|
| `` ` `` | `` ` `` | `;` |
| Q | q | / |
| W | w | ' |
| E | e | ק |
| R | r | ר |
| T | t | א |
| Y | y | ט |
| U | u | ו |
| I | i | ן |
| O | o | ם |
| P | p | פ |
| [ | [ | ] |
| ] | ] | [ |
| A | a | ש |
| S | s | ד |
| D | d | ג |
| F | f | כ |
| G | g | ע |
| H | h | י |
| J | j | ח |
| K | k | ל |
| L | l | ך |
| ; | ; | ף |
| ' | ' | , |
| Z | z | ז |
| X | x | ס |
| C | c | ב |
| V | v | ה |
| B | b | נ |
| N | n | מ |
| M | m | צ |
| , | , | ת |
| . | . | ץ |
| / | / | . |

### 4.4 Reference: shifted symbols

| Key | US | Hebrew |
|---|---|---|
| Shift+9 | ( | ) |
| Shift+0 | ) | ( |
| Shift+, | < | > |
| Shift+. | > | < |
| Shift+[ | { | } |
| Shift+] | } | { |
| Shift+\ | \| | \| |
| Shift+; | : | : |
| Shift+' | " | " |
| Shift+/ | ? | ? |

Bavel uses what the layout really produces with Shift. The mirrored parentheses are correct: they display the right way round in right-to-left text.

## 5. Architecture and implementation

One executable, no runtime dependencies, built on the `windows` crate and Win32. No WinForms, no `SendKeys`, no fixed sleeps.

### 5.1 Workspace

| Crate | Content |
|---|---|
| `bavel-core` | No Win32. `LayoutMap`, `convert(text, &LayoutMap) -> String`, all of FR-5. Full unit tests; runs on Linux CI |
| `bavel-win` | Building `LayoutMap` from layouts, clipboard, `SendInput`, focus and process detection, layout switching, UI Automation probe |
| `bavel` (binary) | Message loop, hotkey, tray, settings, autostart, `--dump-map`, `probe` |

### 5.2 Modules

| Module | Responsibility | Main Win32 |
|---|---|---|
| `main` | Mutex, hidden top-level window (`WS_POPUP`, `WS_EX_TOOLWINDOW`, never shown; Q35), message loop; menu commands also accepted as `WM_COMMAND` (Q39) | `CreateMutexW`, `CreateWindowExW`, `GetMessageW` |
| `hotkey` | Key names, register and unregister | `RegisterHotKey` (`MOD_NOREPEAT`), `UnregisterHotKey`, `WM_HOTKEY` |
| `worker` | Separate thread for a conversion, queue of length 1, busy flag | `std::thread`, `std::sync::mpsc` |
| `focus` | Focused window, thread, process, image name, elevation | `GetGUIThreadInfo`, `GetWindowThreadProcessId`, `QueryFullProcessImageNameW`, `GetClassNameW`, `OpenProcessToken` |
| `layouts` | Layout list, active layout, maps | `GetKeyboardLayoutList`, `GetKeyboardLayout`, `ToUnicodeEx`, `MapVirtualKeyExW` |
| `clipboard` | Back up all formats, write text, restore, exclusion from history | `OpenClipboard` with retries, `EnumClipboardFormats`, `GetClipboardSequenceNumber`, `RegisterClipboardFormatW`, `GetOpenClipboardWindow` |
| `input` | Key combinations, waiting for modifier release | `SendInput`, `GetAsyncKeyState` |
| `apps` | Profiles by process name (Word, Acrobat, terminals) | |
| `switch_layout` | Layout change in the target window | `PostMessageW(WM_INPUTLANGCHANGEREQUEST)` |
| `tray` | Icon, menu, tooltip, notifications | `Shell_NotifyIconW`, `TrackPopupMenu` |
| `config` | TOML read and write, defaults | `serde`, `toml` |
| `autostart` | Run value | `RegSetValueExW` |
| `probe` | FR-9 | UI Automation COM (`IUIAutomation`, `IUIAutomationTextPattern2`) |

### 5.3 Conversion flow

1. `WM_HOTKEY` reaches the message loop and is handed to the worker. Busy: ignore.
2. Wait for modifier release (FR-1.7).
3. Context: focused window, process, profile, elevation, active HKL. Terminal (FR-8.1), elevated (FR-8.2) or no valid pair (FR-2.5): stop here, nothing touched.
4. Back up the clipboard: every HGLOBAL format (`CF_UNICODETEXT`, `CF_DIB`, `CF_HDROP`, HTML, RTF, private formats). Skip GDI handle formats (`CF_BITMAP`, `CF_ENHMETAFILE`, `CF_PALETTE`, `CF_OWNERDISPLAY`, `CF_GDIOBJFIRST` to `CF_GDIOBJLAST`); Windows synthesizes `CF_BITMAP` from `CF_DIB`. Reading a delayed-rendered format makes the owner render it, which can be slow for a large Office copy.
5. Copy (FR-3.2).
6. No text: select per profile (FR-4) and copy again. Still none: restore and stop.
7. Convert with `bavel_core::convert`.
8. Result equals input: restore and stop, no paste.
9. Write the result as `CF_UNICODETEXT` with delayed rendering: a null handle, and the text is handed over on `WM_RENDERFORMAT` at the moment a program reads it (Q40). Put `CF_LOCALE` with the LANGID of the result's language, so ANSI text synthesized for older readers keeps Hebrew (Q46). Add `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` (DWORD 0), `CanUploadToCloudClipboard` (DWORD 0) and `Clipboard Viewer Ignore` (Q44), so the temporary text stays out of Win+V history and clipboard managers such as Ditto.
10. Check that the focused window is still the one from step 3. If not: restore and stop.
11. Ctrl+V. Then wait until the target asks for the text (`WM_RENDERFORMAT`), up to `paste_max_wait_ms` (default 2000); then until `GetOpenClipboardWindow` is null and at least `paste_settle_ms` (default 30). Office programs (Word, Excel, Outlook, PowerPoint, OneNote) read the clipboard more than once around a paste: wait 300 ms more (Q45). If the text was requested before Ctrl+V, a clipboard monitor read it: wait for `GetOpenClipboardWindow` as the only signal (Q40). Measured: Edit, Notepad and Chrome ask 1 to 6 ms after Ctrl+V, Word and Excel 50 to 110 ms.
12. Restore the original clipboard; if it was empty, empty it.
13. Switch layout (FR-6).

### 5.4 Sending keys

- Each combination is one `SendInput` call with all key-downs and key-ups, scan codes from `MapVirtualKeyExW`, and `KEYEVENTF_EXTENDEDKEY` for Home, End, arrows, Insert and Delete.
- No `keybd_event`, no `SendKeys`.

### 5.5 Application profiles

| App | Process | Copy | Select when nothing is selected | Paste |
|---|---|---|---|---|
| Default | anything else | Ctrl+C | Home, Shift+End, line break dropped (FR-4.1) | Ctrl+V |
| Word | `WINWORD.EXE` | Ctrl+C | Home, Shift+End, paragraph mark dropped (FR-4.2) | Ctrl+V |
| Excel | `EXCEL.EXE` | Ctrl+Enter, then Ctrl+C copies the whole cell | not used | Ctrl+V into the selected cell (Q43) |
| Acrobat | `Acrobat.exe`, `AcroRd32.exe` | Ctrl+C | Ctrl+A | Ctrl+V |
| Terminals | FR-8.1 | not used | not used | not used |

Excel (Q12, Q43): the acceptance test failed (in a right-to-left sheet in edit mode, Home stops at the last word), so Excel has its own profile. Ctrl+Enter commits the cell and leaves it selected, Ctrl+C copies the whole cell (the trailing CR/LF is removed), and the result is pasted into the selected cell, which replaces its content. Pasting reuses the tested path. When the copy holds a tab or a line break (more than one cell selected), nothing is converted. The focus check of 5.3 step 10 uses the window focused after Ctrl+Enter.

Profiles live in a table in the code. No profile overrides in the settings file in v1.

### 5.6 Build

- Target `x86_64-pc-windows-msvc`, static CRT (`-C target-feature=+crt-static`), `#![windows_subsystem = "windows"]`, `panic = "abort"`, `lto = true`, `opt-level = "s"`.
- Embedded manifest: `asInvoker`, PerMonitorV2 DPI, Windows 10/11 compatibility, UTF-8 active code page.
- Allowed crates: `windows` (pinned to `=0.61.3`, Q34), `serde`, `toml`, `log` with a small file logger, `anyhow` or `thiserror`. Build dependency: `embed-resource`, for one `.rc` file with the file icon, the manifest and the version information (Q28). Dev dependency of `bavel-core`: `proptest` (Q29). Any other crate needs a reason in the PR.

## 6. Settings, UI, install

### 6.1 Settings

One TOML file, `%APPDATA%\Bavel\config.toml`, created with defaults when missing. When the environment variable `BAVEL_HOME` is set, the settings, the log and `probe.csv` live in that folder instead, and the first run does not turn on start with Windows (Q38, for tests). Saving in the settings window writes the file and applies it at once. A change made by hand in the file is picked up through "Reload settings" in the tray menu.

| Key | Default | Meaning |
|---|---|---|
| `hotkey` | `"F1"` | FR-1 |
| `enabled` | `true` | Bavel active |
| `primary_layout` | `"auto"` | HKL in hex (`"00000409"`) or `auto` (FR-2.3, Q25). An exact HKL match wins; a value whose high word is 0 matches the first layout with that LANGID (Q36) |
| `secondary_layout` | `"auto"` | HKL in hex (`"0000040D"`) or `auto` (FR-2.3), matched as `primary_layout` (Q36) |
| `switch_layout_after_convert` | `true` | FR-6 |
| `restore_clipboard` | `true` | Restore the original clipboard |
| `copy_timeout_ms` | `300` | FR-3.2 |
| `paste_settle_ms` | `30` | 5.3 step 11 |
| `paste_max_wait_ms` | `2000` | 5.3 step 11: longest wait for the target to ask for the text (Q40) |
| `beep` | `false` | FR-7.5 |
| `log_level` | `"info"` | Log at `bavel-<computer>.log` in the log folder, up to 1 MB, rotated. Only `trace` writes the converted text (Q47, Q49) |
| `diagnostics` | `true` | Write `events-<computer>.jsonl` (6.3, Q49) |
| `log_folder` | `''` | Folder of the log and events files; empty means the folder of `config.toml`. Environment variables are expanded. Written as a TOML literal string, so backslashes need no doubling. A folder that cannot be created falls back to the default with a tray message (Q49) |

### 6.2 UI

- Tray menu as in FR-7.1.
- Settings window (D48): every key of 6.1 in four sections (general, languages, after the conversion, advanced), plus start with Windows. The hotkey is a list of the allowed keys; a key that another program holds is refused on Save. The layout lists show the installed layouts of each kind by language name, with "automatic" first. The milliseconds are checked against the ranges of 6.1. Save writes the file and applies it as "Reload settings" does; Enter saves, Esc cancels. A link opens the file in Notepad.
- Hotkey dialog: a small Win32 dialog that captures one key (FR-1.6), Save and Cancel. Save unregisters the old key, registers the new one, and on failure restores the old one and shows a message.
- UI text in Hebrew, right to left: menus with `MFT_RIGHTORDER` and `MFT_RIGHTJUSTIFY`, dialog with `WS_EX_LAYOUTRTL`.

### 6.3 Install and run

- Distributed as `Bavel-Setup-<version>.exe`, an Inno Setup installer built by the release workflow (D50). It installs per user, with no admin rights, to `%LOCALAPPDATA%\Programs\Bavel\`, adds a Start menu shortcut and an entry in Apps, turns on start with Windows (a task on the wizard, ticked by default), closes a running Bavel before it replaces the file, and starts Bavel at the end. The release also carries the bare `bavel.exe` for running without installing.
- Start with Windows: value `Bavel` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, full quoted path. No admin rights.
- First run (no settings file): one tray notification explaining the hotkey; "Start with Windows" on.
- Another program that holds the same hotkey: whichever starts second gets the FR-1.5 message.
- Uninstall: from Apps in Windows Settings. The uninstaller closes Bavel and removes the program, its shortcuts and the Run value; the settings and logs in `%APPDATA%\Bavel` stay. `bavel --uninstall` deletes the Run value and the settings folder.
- Diagnostics (Q47, Q49): while `diagnostics` is on, every press and every lifecycle event is one JSON line in `events-<computer>.jsonl` in the log folder (rotated at 5 MB, three files kept): computer, app, profile, outcome, step times, which program read the text, log messages during the press, and a flag when the same window got another press within 10 s. The text itself is never written, only its length. The computer name in the file names lets several computers share one synced folder. `bavel --report [days]` summarizes every events file in the folder, per computer.

## 7. Edge cases, performance, tests

### 7.1 Performance targets

Goals to measure, not acceptance gates (Q18). Reliability wins over speed: if an application needs longer waits, Bavel waits.

| Measure | Goal |
|---|---|
| Key press to text replaced, Notepad, 50-character line | Under 150 ms on average, under 300 ms worst case |
| Same in Chrome or Word | Under 250 ms on average |
| Memory while idle | Under 10 MB |
| CPU while idle | 0%, no polling, no timers |
| Executable size | Under 2 MB |
| Startup | Under 200 ms |

### 7.2 Edge cases

| Case | Behavior |
|---|---|
| Password field or a field that blocks copying | Copy returns nothing: do nothing, clipboard restored |
| No focused window (desktop) | Do nothing |
| Terminal | FR-8.1 |
| Elevated window | FR-8.2 |
| Another program holds the clipboard | Up to 10 `OpenClipboard` attempts, 10 ms apart, then cancel and log |
| Clipboard held image or files before the press | Afterwards it holds exactly the same content |
| Clipboard managers, Win+V history | No entry for the temporary text (5.3 step 9) |
| Focus moved during the operation | Cancel before pasting, restore the clipboard (5.3 step 10) |
| Second press right after a conversion of the whole line | Converts the line back |
| Second press right after a conversion of a selection | Converts the whole line, including text outside the old selection. Accepted; undo is Ctrl+Z (Q11) |
| Layouts added or removed while running | Picked up on "Reload settings" or a restart (Q26) |
| Wrapped line in a multi-line field | Only the visual line |
| VS Code, no selection | FR-8.3 |

### 7.3 Unit tests (`bavel-core`)

- Every row of appendix B, run against a map built from the 4.3 and 4.4 tables (after the dump confirms them).
- Round trip: for any string made only of letters of one layout, `convert(convert(s)) == s`, except a string made only of the Hebrew letters on punctuation keys (`ף ת ץ`): it converts to text with no letters, which FR-5.2 converts back as secondary to primary (Q33).
- Property tests (`proptest`): length in characters is preserved; newlines stay at the same positions.

### 7.4 Manual acceptance tests (Windows 11, Hebrew and English)

- [ ] Notepad: a selection is converted, and only it. Without a selection the caret's whole line is converted.
- [ ] Word: same, the paragraph mark is kept. One Hebrew line and one English line.
- [ ] Chrome: textarea, input field, Gmail compose, WhatsApp Web.
- [ ] Outlook: message body.
- [ ] Excel: cell in edit mode (decides the 5.5 fallback).
- [ ] VS Code with a selection: converted. Without a selection: behaves as FR-8.3 describes.
- [ ] Windows Terminal and cmd: nothing happens, a running process is not stopped, the clipboard is untouched.
- [ ] Notepad running as admin: nothing happens, the clipboard is untouched.
- [ ] After a conversion the window's layout is the language of the last letter of the result.
- [ ] Clipboard restored: text, image, files from Explorer.
- [ ] Win+V history does not contain the temporary text.
- [ ] Changing the hotkey to Pause works at once and survives a restart.
- [ ] Caps Lock and Print Screen as hotkeys, per FR-1.4.
- [ ] A hotkey taken by another program: message, no crash.
- [ ] Start with Windows: Bavel runs after sign-in.
- [ ] Second instance: message and exit.
- [ ] `bavel probe`: one CSV row per press in Notepad, Chrome, Word, VS Code.

## 8. Out of scope and v2

| Item | Plan |
|---|---|
| UI Automation for reading the selection and the caret line, with fallback to the clipboard | v2, decided on FR-9 measurements. Also solves VS Code without the setting |
| Converting only the last word, or what was typed since the last layout switch | Not planned |
| Double tap of a modifier as trigger, any low-level keyboard hook | Rejected (Q3) |
| Terminal support | Not planned for v1. PowerShell (PSReadLine) is the only candidate, untested |
| Running elevated through Task Scheduler | Possible later |
| Reverse text, case swap, translation, search, QR, snippets, speech | Not planned |

## Appendix A: decisions

Decided on 2026-12-02. Options, trade-offs and reasons for each: [docs/decisions.md](docs/decisions.md).

| # | Topic | Decision | Where |
|---|---|---|---|
| Q1 | Default hotkey | F1 | FR-1.1 |
| Q2 | Allowed keys | Single key: F1 to F12, Caps Lock, Insert, Print Screen, Pause, Scroll Lock | FR-1.2, FR-1.4 |
| Q3 | Double tap of Shift | No, no keyboard hook | 8 |
| Q4 | No selection | Whole line | FR-4 |
| Q5 | VS Code | No special handling in v1 | FR-8.3 |
| Q6 | Terminals | Not supported in v1 | FR-8.1 |
| Q7 | Direction | Per character | FR-5.1 |
| Q8 | Context for punctuation | Same word first | FR-5.2 |
| Q9 | Uppercase | Capital before a non-letter kept, Caps Lock, acronyms | FR-5.4 |
| Q10 | Punctuation keys, Hebrew to English | The character the key really types | 4.1 |
| Q11 | Re-select after converting | No | FR-3.4 |
| Q12 | Excel | Paste; type only if the test fails | 5.5 |
| Q13 | Layout after converting | Language of the last letter of the result | FR-6.1 |
| Q14 | Name | Bavel | |
| Q15 | Repository | Its own repository | |
| Q17 | Elevated window | Nothing happens | FR-8.2 |
| Q18 | Performance | Goals, not gates | 7.1 |
| Q20 | UI Automation | Clipboard in v1, UI Automation in v2, measure from now | FR-3.2, FR-9 |
| Q21 | Apostrophe from Hebrew comma | Plain `'` | 4.1 |
| Q23 | Capital before a digit or punctuation | Kept | FR-5.4 |
| Q24 | Punctuation next to a kept capital | Unchanged | FR-5.2a |
| Q25 | Which English layout is primary | `primary_layout` setting | FR-2.3, 6.1 |
| Q26 | When to read the layout list | Startup and "Reload settings" only | FR-2.1, FR-2.7, 7.2 |
| Q27 | Knowing the target has pasted | Spec's method; delayed rendering if a test fails | 5.3 |
| Q28 | Exe resources | `embed-resource` build dependency | 5.6 |
| Q29 | Property tests | `proptest` dev dependency | 5.6, 7.3 |
| Q30 | Checking the layout switch | Poll every 5 ms, up to 50 ms | FR-6.2 |
| Q31 | Elevation cannot be read | Treat as elevated | FR-8.2 |
| Q32 | Character missing from the map of its direction | Look it up in the other map | FR-5.3 |
| Q33 | Round-trip property | Not for text that converts to no letters | 7.3 |
| Q34 | `windows` crate version | `=0.61.3` | 5.6 |
| Q35 | Main window | Hidden top-level window, not message-only | 5.2 |
| Q36 | Matching a hex layout setting | Exact HKL first, then LANGID | 6.1 |
| Q37 | Line selection that includes the line break | Shrink by one character and verify | FR-4.1 |
| Q38 | Test isolation | `BAVEL_HOME` | 6.1 |
| Q39 | Driving the tray menu from tests | `WM_COMMAND` to the main window | 5.2 |
| Q40 | Knowing the target has pasted | Delayed rendering; `paste_max_wait_ms` 2000 | 5.3 |
| Q41 | Caps Lock and Print Screen | Dropped from the hotkeys | FR-1.2, FR-1.4 |
| Q42 | Word paragraph mark | One arrow step, checked with a copy | FR-4.2 |
| Q43 | Excel | Commit, copy the cell, paste into it | 5.5 |
| Q44 | Clipboard managers | `Clipboard Viewer Ignore` | 5.3 |
| Q45 | Office reads the clipboard twice | 300 ms more before restoring | 5.3 |
| Q46 | Hebrew pasted as `????` | `CF_LOCALE` with the result | 5.3 |
| Q47 | Following up in daily use | `events.jsonl`, `bavel --report`, log level `info` | 6.1, 6.3 |
| Q49 | Logs from more than one computer | `diagnostics` and `log_folder` settings; computer name in file names | 6.1, 6.3 |

## Appendix B: test vectors

Each row is an input and the output Bavel must give with the US and Hebrew (Standard) layouts. "Why" names the rule or decision a row checks. Rows marked "dump" depend on the shifted-symbol table, confirmed on 2026-12-02 (4.4). The same rows run as unit tests (`crates/bavel-core/tests/appendix_b.rs`).

| Input | Output | Why |
|---|---|---|
| `akuo` | `שלום` | |
| `שלום` | `akuo` | |
| `hello world` | `יקךךם 'םרךג` | |
| `'םרךג` | `world` | Leading `'` takes the next letter's direction |
| `t,h` | `אתי` | |
| `tr.` | `ארץ` | |
| `t.` | `אץ` | |
| `.t` | `ץא` | |
| `akuo.` | `שלוםץ` | |
| `שלום.` | `akuo/` | |
| `שלום .t` | `akuo ץא` | Q8 |
| `akuo, nv bannk?` | `שלוםת מה נשממל?` | |
| `שלום, מה שלומך?` | `akuo' nv akunl?` | Q21 |
| `hello שלום` | `יקךךם akuo` | Mixed text, both directions |
| `Hello שלום` | `יקךךם akuo` | |
| `AKUO` | `שלום` | Caps Lock |
| `HELLO` | `יקךךם` | Caps Lock |
| `NASA` | `משדש` | Caps Lock (only letters in the text) |
| `A` | `ש` | |
| `Hello World` | `יקךךם 'םרךג` | |
| `iPhone` | `ןפיםמק` | |
| `Aש` | `Aa` | FR-5.4 rule 1 |
| `Hקךךם` | `Hello` | FR-5.4 rule 1 |
| `Hקךךם עולם` | `Hello guko` | |
| `שלום USA` | `akuo USA` | Q9 acronym |
| `akuo USA` | `שלום USA` | Q9 acronym |
| `akuo NASA` | `שלום NASA` | Q9 acronym |
| `שלום A1` | `akuo A1` | FR-5.4 rule 1, Q23 |
| `akuo B2B` | `שלום B2נ` | Rule 1 keeps the first `B`; the last is the last character |
| `שלום A` | `akuo ש` | Last character: rule 1 does not apply |
| `A1` | `ש1` | All letters capitals: rule 1 does not apply |
| `A.` | `שץ` | Same |
| `שלום A-b` | `akuo A-נ` | Q23 |
| `שלום A` + tab + `b` | `akuo A` + tab + `נ` | Only a space stops rule 1 |
| `שלום USA.` | `akuo USA.` | Q9, Q24 |
| `שלום A,` | `akuo A,` | Q24 |
| `שלום I'm` | `akuo I'צ` | Q24 |
| `123 akuo` | `123 שלום` | |
| `שורה1` | `aurv1` | |
| `vnjhr 1/5` | `המחיר 1.5` | |
| `akuo 1.5` | `שלום 1ץ5` | Faithful to the key that was pressed |
| `1234` | `1234` | |
| `e-mail` | `ק-צשןך` | |
| `www.google.com` | `'''ץעםםעךקץבםצ` | |
| `גכ'` | `dfw` | |
| `גםמ,א` | `don't` | Q21 |
| `ש,` | `a'` | Q21 |
| `ש/` | `aq` | Q10 |
| `ש;` | ``a` `` | Q10 |
| `,` | `'` | No letters: secondary to primary. Q21 |
| `/` | `q` | Q10 |
| `;` | `` ` `` | Q10 |
| `.` | `/` | |
| `'` | `w` | |
| `w` | `'` | |
| `` ` `` | `;` | |
| `a'` | `ש,` | |
| `a,` | `שת` | |
| `a;` | `שף` | |
| `a?` | `ש?` | |
| `a~` | `ש~` | |
| `ש]` | `a[` | |
| `ש)` | `a(` | |
| `(test)` | `)אקדא(` | Mirrored, displays correctly in RTL |
| `<a>` | `>ש<` | |
| `[x]` | `]ס[` | |
| `{x}` | `}ס{` | dump |
| `a{` | `ש}` | dump |
| `a\|` | `ש\|` | dump |
| `"quote"` | `"/וםאק"` | |
| `שורה1` + newline + `akuo` | `aurv1` + newline + `שלום` | FR-5.5 |
