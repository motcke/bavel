# Decision record

Every product and design decision behind [SPEC.md](../SPEC.md), with the options that were on the table and the reason for the choice. Decision Dn here is question Qn in appendix A of the spec.

To change a decision, add a new entry that supersedes the old one, and keep the old one with its status changed to "Superseded by ...". Do not edit history.

## The premise behind most choices

The tool exists for one situation: a person types while looking at the keyboard, not at the screen, and the layout was wrong. They may have typed several sentences that way, switched layouts halfway with Alt+Shift without noticing, and even pressed Shift for a capital letter on a word they thought was English while the layout was Hebrew.

Two rules follow, and many decisions below lean on them:

1. **Faithful to the key.** The right output for a character is what the same physical key produces in the other layout. Not what looks plausible on screen.
2. **Fewer edge cases.** A smaller tool that behaves predictably is preferred over special handling for every application.

## Index

| # | Topic | Decision | Status |
|---|---|---|---|
| [D1](#d1-default-hotkey) | Default hotkey | F1 | Accepted |
| [D2](#d2-allowed-hotkeys) | Allowed hotkeys | A single key: F1 to F12 and a few rarely used keys | Accepted, verify keys |
| [D3](#d3-no-keyboard-hook) | Double tap of Shift as a trigger | No, and no low-level keyboard hook | Accepted |
| [D4](#d4-no-selection-converts-the-line) | What to convert with no selection | The whole line | Accepted |
| [D5](#d5-no-special-handling-for-vs-code) | VS Code | No special handling in v1 | Accepted |
| [D6](#d6-terminals-are-not-supported) | Terminals | Not supported in v1 | Accepted |
| [D7](#d7-direction-per-character) | Conversion direction | Per character | Accepted |
| [D8](#d8-punctuation-context-same-word-first) | Direction of punctuation | Nearest letter in the same word first | Accepted |
| [D9](#d9-uppercase-letters) | Uppercase Latin letters | Capital before a Hebrew letter kept, Caps Lock, acronyms | Accepted, rule 1 superseded by D23 |
| [D10](#d10-punctuation-keys-map-to-what-the-key-types) | Punctuation keys, Hebrew to English | The character the key really types | Accepted |
| [D11](#d11-no-re-selection-after-converting) | Select the result after converting | No | Accepted |
| [D12](#d12-excel-pastes-like-everything-else) | Excel | Paste; a separate path only if a test fails | Superseded by D43 |
| [D13](#d13-switch-to-the-language-of-the-last-letter) | Layout after converting | Language of the last letter of the result | Accepted |
| [D14](#d14-name-bavel) | Name | Bavel | Accepted |
| [D15](#d15-separate-repository) | Repository | Separate | Accepted |
| [D17](#d17-elevated-windows-do-nothing) | Elevated windows | Do nothing | Accepted |
| [D18](#d18-performance-targets-are-goals) | Performance targets | Goals, not gates | Accepted |
| [D20](#d20-clipboard-in-v1-ui-automation-in-v2) | How to read the text | Clipboard in v1, UI Automation in v2, measure now | Accepted |
| [D21](#d21-plain-apostrophe) | Apostrophe from a Hebrew comma | Plain `'` | Accepted |
| [D22](#d22-technical-choices) | Technical choices | See table | Accepted |
| [D23](#d23-capitals-before-a-non-letter) | Capital before a digit or punctuation | Kept | Accepted, supersedes D9 rule 1 |
| [D24](#d24-punctuation-next-to-a-kept-capital-stays) | Punctuation next to a kept capital | Stays unchanged | Accepted |
| [D25](#d25-setting-for-the-primary-layout) | Which English layout is primary | A `primary_layout` setting | Accepted |
| [D26](#d26-layout-list-read-at-startup-and-on-reload) | When to read the layout list | At startup and on "Reload settings" only | Accepted |
| [D27](#d27-paste-wait-measure-before-changing) | Knowing the target has pasted | The spec's method; delayed rendering if a test fails | Superseded by D40 |
| [D28](#d28-embed-resource-for-the-exe-resources) | Icon and resources in `bavel.exe` | `embed-resource` as a build dependency | Accepted |
| [D29](#d29-proptest-for-tests) | Property tests | `proptest` as a dev dependency | Accepted |
| [D30](#d30-poll-for-the-layout-switch) | Checking the layout switch | Poll every 5 ms, up to 50 ms | Accepted |
| [D31](#d31-unknown-elevation-counts-as-elevated) | Elevation cannot be read | Treat as elevated | Accepted |
| [D32](#d32-look-up-in-the-other-map-when-the-direction-map-has-no-entry) | Character missing from its direction's map | Look it up in the other map | Accepted |
| [D33](#d33-round-trip-property-excludes-text-that-converts-to-no-letters) | Round-trip property of 7.3 | Only for text that keeps a letter | Accepted |
| [D34](#d34-windows-crate-pinned-to-0613) | Version of the `windows` crate | `=0.61.3` | Accepted |
| [D35](#d35-hidden-top-level-window-instead-of-a-message-only-window) | Main window | Hidden top-level window | Accepted |
| [D36](#d36-how-a-hex-layout-setting-matches-an-installed-layout) | Matching a hex layout setting | Exact HKL first, then LANGID | Accepted |
| [D37](#d37-drop-a-trailing-line-break-from-the-line-selection) | Line selection that includes the line break | Shrink it by one character | Accepted |
| [D38](#d38-bavel_home-for-tests) | Test isolation | `BAVEL_HOME` folder; no autostart on its first run | Accepted |
| [D39](#d39-menu-commands-reachable-by-wm_command) | Driving the tray menu from tests | `WM_COMMAND` to the main window | Accepted |
| [D40](#d40-delayed-rendering-for-the-paste) | Knowing the target has pasted | Delayed rendering (D27 triggered); wait up to 2000 ms | Accepted |
| [D41](#d41-caps-lock-and-print-screen-dropped-from-the-hotkeys) | Caps Lock and Print Screen as hotkeys | Dropped, per FR-1.4 | Applied per FR-1.4 |
| [D42](#d42-word-paragraph-mark-checked-with-a-copy) | Word paragraph mark (FR-4.2) | One arrow step, checked with a copy | Accepted |
| [D43](#d43-excel-commit-the-cell-copy-it-paste-into-it) | Excel (SPEC 5.5 fallback) | Ctrl+Enter, copy the cell, paste into it | Accepted |
| [D44](#d44-clipboard-viewer-ignore-format) | Clipboard managers such as Ditto | Also set `Clipboard Viewer Ignore` | Accepted |
| [D45](#d45-longer-wait-before-restoring-in-office) | Office reads the clipboard twice | 300 ms more before restoring | Accepted |
| [D46](#d46-cf_locale-set-with-the-converted-text) | Hebrew pasted as `????` in Word | Set `CF_LOCALE` to the language of the text | Accepted |
| [D47](#d47-diagnostics-file-eventsjsonl) | Following up on Bavel in daily use | `events.jsonl`, `bavel --report`, log level `info` | Accepted; file names and folder changed by D49 |
| [D48](#d48-settings-window-and-a-left-click-that-opens-the-menu) | Editing settings; left click on the tray icon | A native settings window; left click opens the menu | Accepted |
| [D49](#d49-log-settings-and-computer-name) | Logs from more than one computer | `diagnostics`, `log_folder`, computer name in file names | Accepted |
| [D50](#d50-an-installer-in-the-release) | How users get Bavel onto a computer | Inno Setup installer, per user, built by a release workflow | Accepted |
| [D51](#d51-the-app-icon) | Icon of the exe, tray, windows and installer | The Bavel logo; gray and orange copies for the tray states | Accepted |

D16 and D19 are not used.

---

## D1. Default hotkey

**Decision:** F1.

| Option | For | Against |
|---|---|---|
| **F1** | Easy to find without looking; one key | Takes over F1 (help) in every application while Bavel runs |
| F10 | Leaves help alone | F10 also opens the menu bar in many apps |

**Why:** Bavel is pressed many times a day, and F1 is the easiest function key to hit blind. Help is rarely needed.

**Consequence:** Anyone who needs F1 help picks another key in the settings (D2).

## D2. Allowed hotkeys

**Decision:** The hotkey is one key with no modifiers: F1 to F12, Caps Lock, Insert, Print Screen, Pause, Scroll Lock.

| Option | For | Against |
|---|---|---|
| F1 to F12, A to Z, 0 to 9, with Ctrl/Alt/Shift/Win | Familiar from other tools | Combinations are slower to press and collide with app shortcuts |
| Any non-modifier key, with or without modifiers | Most flexible | More UI and validation for no real need |
| **Single unused keys** | One press, no collisions | Some of these keys have side effects that must be checked |

**Why:** The hotkey should be a key that nothing else uses and a single press. Keys that are almost never used (Pause, Scroll Lock, Insert) fit that well.

**Consequence:** Two keys must be verified during development (FR-1.4). Caps Lock may still toggle when registered as a hotkey; if so it is dropped, because suppressing it would need a keyboard hook (D3). Print Screen opens the capture tool on Windows 11 by default and may refuse registration.

## D3. No keyboard hook

**Decision:** No double-tap trigger, and no low-level keyboard hook anywhere in v1.

**Why:** A hook that sees every keystroke adds risk for little gain: antivirus tools flag such programs, and a slow hook delays every key the user types. The hotkey alone covers the need.

**Consequence:** Anything that would need a hook is out: "convert what was typed since the last layout switch", suppressing Caps Lock's toggle.

## D4. No selection converts the line

**Decision:** With nothing selected, select the whole visual line (Home, Shift+End) and convert it.

| Option | For | Against |
|---|---|---|
| **Whole line** | Familiar, simple, works in every app | A long line that is mostly correct gets converted too |
| Last word (Ctrl+Shift+Left) | Converts exactly the latest typing | A wrong layout usually spans several words, so one press is not enough |
| Since the last layout switch | Most precise | Needs a keyboard hook (D3) |

**Why:** It matches the premise: the user typed several words wrong without looking, so the fix should cover more than one word. The accepted cost: correct text on the same line is converted too. When that matters, the user selects the part to fix first.

## D5. No special handling for VS Code

**Decision:** No VS Code code in v1. Users turn off `editor.emptySelectionClipboard` in VS Code.

**Context:** In VS Code, Ctrl+C with nothing selected copies the whole line. Bavel then believes there was a selection, and the paste inserts a converted copy of the line instead of replacing it.

| Option | For | Against |
|---|---|---|
| Detect VS Code's clipboard marker (`vscode-editor-data`) | Targeted | Not certain the marker reaches the Windows clipboard; Electron may wrap it in a Chromium format |
| UI Automation to detect a selection | Solves every similar editor | Deferred to v2 (D20) |
| **Turn off the VS Code setting** | One line, no code | Depends on a setting outside Bavel |

**Why:** Fewer edge cases. The setting removes the problem completely, and v2 solves it in general.

## D6. Terminals are not supported

**Decision:** In Windows Terminal, console windows and mintty, Bavel sends no keys and does not touch the clipboard.

**Context:** Two problems. Ctrl+C with no selection stops the running process. And a terminal selection is a selection of screen text, not of the input line, so pasting does not replace it; the text goes in at the prompt's cursor.

| Option | For | Against |
|---|---|---|
| Ctrl+Shift+C / Ctrl+Shift+V | Avoids stopping the process | Still cannot replace the selected text |
| PowerShell only: Home, Shift+End select the input line, Ctrl+C/V work on it | Covers the common case | Untested; cmd and bash not covered |
| **Do nothing in terminals** | Zero risk | No fix in terminals |

**Why:** Dropping the feature is better than taking on complications; no option was known to work well without them.

## D7. Direction per character

**Decision:** Each character's direction is decided on its own: a Latin letter goes to the other layout, a Hebrew letter goes to English. Mixed text is converted both ways at once.

| Option | For | Against |
|---|---|---|
| **Per character** | Matches the premise: the user may have switched layouts midway without noticing; each part gets fixed | An English word typed on purpose inside a wrong Hebrew sentence becomes gibberish |
| By majority of letters | More predictable | With whole-line conversion (D4) it would break the correct part |

**Why:** The premise (switching layouts mid-text without noticing) is exactly the case per-character handles.

## D8. Punctuation context: same word first

**Decision:** A non-letter takes the direction of the nearest letter before it in the same word, then after it in the same word, then before it anywhere, then after it anywhere. No letters at all: Hebrew to English.

| Option | For | Against |
|---|---|---|
| Nearest letter before it anywhere, else after it | Simpler search | A word that starts with punctuation takes the language of the previous word: `שלום .t` gives `akuo /א` |
| **Same word first** | Punctuation belongs to the word it touches: `שלום .t` gives `akuo ץא` | One more step in the search |

**Why:** Punctuation attached to a word was typed together with that word, in the same layout.

## D9. Uppercase letters

**Status:** Rule 1 superseded by [D23](#d23-capitals-before-a-non-letter) on 2026-12-02. The other rules stand.

**Decision:** Four rules, in order (FR-5.4):

1. A Latin capital immediately followed by a Hebrew letter is kept.
2. If the text has at least 2 letters and every letter, of any script, is a Latin capital: Caps Lock was on; convert them all.
3. Otherwise a run of 2 or more Latin capitals is kept (acronyms).
4. Any other capital converts like its lowercase letter.

**Why each rule:**

| Rule | The situation it serves |
|---|---|
| 1 | On the Hebrew layout, Shift plus a letter gives a Latin capital. A typist who thinks they are on English and capitalizes the first letter produces `Hקךךם`; the right result is `Hello` |
| 2 | Caps Lock on, typing Hebrew on the English layout, gives `AKUO`; the right result is `שלום`. On the Windows Hebrew layout, Caps Lock also produces Latin capitals, so the same fix applies |
| 3 | An acronym typed on purpose (`USA`, `NASA`) inside converted text should survive |
| 4 | Ordinary capitalized English typed on the wrong layout (`Hello World`) is converted |

**Detail:** rule 2 counts Hebrew letters as "not capitals". Otherwise `Hקךךם` (one Latin letter, a capital) would count as Caps Lock and break rule 1.

**Rejected:** "always convert capitals" (destroys acronyms), and rule 1 alone (barely fires; `USA` is converted because each letter is followed by a letter).

## D10. Punctuation keys map to what the key types

**Decision:** In the Hebrew to English direction, map each character to what its key really produces: `/` to `q`, `;` to `` ` ``, `,` to `'` (D21).

| Character | Result | Reason |
|---|---|---|
| `,` | `'` | The key types `'` on the English layout. `’` (U+2019) would look right in prose but breaks code, URLs and commands (D21) |
| `/` | `q` | The key types `q`. Treating `/` and `.` as a pair that swaps both ways would give `.`, which is not what was pressed |
| `;` | `` ` `` | The key types `` ` ``. Converting it toward Hebrew inside a conversion to English would be wrong |

**Checked and left alone:** numbers inside converted text. `akuo 1.5` gives `שלום 1ץ5`, which looks broken but is faithful: a Hebrew touch typist presses the `/` key for a period, so a `.` typed on the English layout means the ץ key was pressed. `vnjhr 1/5` correctly gives `המחיר 1.5`.

**Considered and rejected:** a rule that avoids final letters (ך ם ן ף ץ) at the start of a word. It contradicts the faithful-to-the-key premise and adds complexity.

## D11. No re-selection after converting

**Decision:** After pasting, the text is not selected and the caret is at its end. Undo is the application's Ctrl+Z.

| Option | For | Against |
|---|---|---|
| **No re-selection** | The user keeps typing right away | A second press after converting a selection converts the whole line |
| Re-select the result | A second press is an exact undo | The next keystroke deletes the text that was just fixed, and the user almost always keeps typing |
| Remember the range for a few seconds | Both | More state; the caret must not move meanwhile |

**Why:** Continuing to type is the common case, and Ctrl+Z already exists.

## D12. Excel pastes like everything else

**Status:** Superseded by [D43](#d43-excel-commit-the-cell-copy-it-paste-into-it), after the acceptance test failed.

**Decision:** Excel uses the default profile. A separate Excel path is built only if acceptance testing shows that pasting into a cell in edit mode fails.

**Why:** Less code, faster. A test decides whether Excel needs more.

## D13. Switch to the language of the last letter

**Decision:** After converting, switch the window's layout to the language of the last letter in the result. No letter: switch to the opposite of the active layout.

| Option | For | Against |
|---|---|---|
| The opposite of the layout before the press | Simple | Wrong when the user already switched: `akuo` typed while on Hebrew becomes `שלום`, and the layout flips to English |
| **Last letter of the result** | Typing continues from the end, so that is the language needed next | |
| Majority of letters in the result | Stable on mixed lines | Not necessarily the language the user continues in |
| Do not switch | | Loses half the value of the tool |

## D14. Name: Bavel

**Decision:** Bavel (בבל), executable `bavel.exe`.

**Why:** Bavel is the Tower of Babel, where the languages got mixed up: short, Hebrew, and it names the problem. Other candidates were Rosetta (already used by Apple and a language-learning product), Tikun, Shifty and Gibberfix.

## D15. Separate repository

**Decision:** Bavel lives in its own repository.

**Why:** A small, self-contained tool that builds and tests on its own. `bavel-core` can be shared with other projects later as a package if needed.

## D17. Elevated windows do nothing

**Decision:** If the focused window runs as administrator and Bavel does not, Bavel does nothing: no keys, no clipboard change, no message.

**Context:** Windows silently drops synthetic keys sent to a higher-privilege window (UIPI), so Ctrl+C would never arrive and nothing would be selected or pasted. Detecting the case up front keeps the clipboard untouched.

**Tested:** Notepad running as administrator; nothing happened and the clipboard was untouched ([acceptance](acceptance/v1.md)).

**Rejected:** always running Bavel elevated. It needs a UAC prompt at every start, and a program that listens to the keyboard with admin rights is a security risk.

## D18. Performance targets are goals

**Decision:** The targets in SPEC 7.1 (under 150 ms in Notepad, under 250 ms in Chrome and Word) are measured goals, not acceptance gates.

**Why:** Each application reads the clipboard at its own pace. Pasting before the target has read it pastes the old text. A hard target would push toward cutting those waits. Reliability comes first.

## D20. Clipboard in v1, UI Automation in v2

**Decision:** v1 reads the text through the clipboard: Ctrl+C, then continue the moment the clipboard sequence number changes, with a time limit. No clearing of the clipboard and no fixed waits. UI Automation comes in v2. v1 already ships a probe mode that measures UI Automation timings per application.

**Context:** the clipboard does two jobs: it tells whether something is selected, and it is the only way that works in every application to read the text at all. Converting the line always, without checking for a selection, would save one copy round only when nothing is selected, and would lose the ability to convert part of a line. Rejected for that reason.

**Native alternatives looked at:**

| Method | Tells selection | Tells caret | Reads text | Works in |
|---|---|---|---|---|
| UI Automation `TextPattern` | Yes | Yes, as an empty range | Yes, including the caret line | Word, Edge, Chrome, Firefox, Notepad, Windows Terminal; partial in Electron and VS Code (not verified here) |
| `EM_GETSEL`, `WM_GETTEXT` | Yes | Yes | Yes | Classic Win32 edit boxes only |
| `GetGUIThreadInfo` | No | Screen position only | No | Apps that use the system caret |
| Ctrl+C (clipboard) | Yes | No | Yes | Nearly everywhere, except terminals and line-copying editors |

None of them can replace a range of text in another application. Writing stays a paste in every option.

**Why defer UI Automation:** it is more code (COM, timeouts, per-app quirks) and its cost is unknown; Chrome builds its accessibility tree on the first query. The probe gives numbers before committing.

## D21. Plain apostrophe

**Decision:** A Hebrew `,` converted to English gives a plain `'`.

| Option | For | Against |
|---|---|---|
| **`'`** | Works in code, URLs, commands and search; it is what the key really produces | Looks less polished in typeset English; Word will not "fix" it because it is pasted, not typed |
| `’` (U+2019) | Typographically right in English prose | Breaks anything technical |

## D22. Technical choices

Technical choices made with the spec, recorded with their reasons.

| Choice | Instead of | Why |
|---|---|---|
| Wait for the clipboard sequence number to change | Clearing the clipboard and fixed sleeps | Continues the moment the app has copied; no lost time, no lost clipboard |
| Back up and restore every clipboard format | Text only | Images, files and rich text survive a press |
| Mark the temporary clipboard text as excluded from history | Nothing | Win+V history and clipboard managers do not fill with temporary text |
| `WM_INPUTLANGCHANGEREQUEST` to the focused window | Sending the Windows language hotkey in a loop | Works whatever the user's Windows language hotkey is |
| Detect applications by process name | Window title substring | A document named "Adobe notes.txt" in Notepad does not trigger the Acrobat path |
| Build layout maps at runtime with `ToUnicodeEx`, once per layout | A fixed table in the code | Works for any layout pair and variant (Hebrew standard or SI-1452), shifted symbols included |
| `SendInput` | `keybd_event` or typing the text | One atomic call per combination, no waiting on the target's message loop |
| Wait for modifiers to be released | A fixed sleep | As fast as the user's fingers |
| Pure conversion crate with no Win32 | Logic mixed with UI | Unit and property tests run anywhere |
| Wait until the target has read the clipboard before restoring it | A fixed short wait | A slow app does not paste the old clipboard |
| Time limit on every clipboard wait | Waiting without a limit | A program holding the clipboard cannot hang the tool |

## D23. Capitals before a non-letter

**Decision:** FR-5.4 rule 1: a Latin capital followed by a character that is neither a Latin letter nor a space is kept, unless every letter in the text is a Latin capital. Supersedes rule 1 of D9, which kept a capital only before a Hebrew letter.

| Option | For | Against |
|---|---|---|
| **Before anything but a Latin letter or a space** | Codes and model numbers survive: `שלום A1` gives `akuo A1`, `akuo B2B` gives `שלום B2נ` | A capital before punctuation is kept too, though the typist may have meant a lowercase letter on the wrong layout |
| Before a Hebrew letter only (D9) | Strictly faithful to the key | Converts the capital in codes such as `A1` |

**Why:** Codes such as `A1` are common in mixed Hebrew and English text, and converting them is the more visible mistake.

**Details:**

| Case | Result |
|---|---|
| Capital is the last character | No next character, the rule does not apply: `שלום A` gives `akuo ש` |
| Every letter in the text is a capital, any count | The rule does not apply: `A1` gives `ש1`, `A.` gives `שץ`. No minimum of 2 letters here, unlike Caps Lock rule 2 |
| Tab or newline after the capital | Only a space stops the rule, so the capital is kept: `שלום A`, tab, `b` gives `akuo A`, tab, `נ` |
| Hyphen after the capital | Kept: `שלום A-b` gives `akuo A-נ` |

## D24. Punctuation next to a kept capital stays

**Decision:** A non-letter whose context letter (FR-5.2) is a capital kept by FR-5.4 rule 1 or 3 is left unchanged.

| Option | For | Against |
|---|---|---|
| **Leave it unchanged** | A kept capital means the text there was typed on the right layout, so the punctuation next to it was too: `שלום USA.` gives `akuo USA.` | One more rule |
| Convert it by the direction of its context letter | No extra rule | `שלום USA.` gives `akuo USAץ`: the acronym survives and its full stop breaks |

**Why:** Keeping a word and breaking its punctuation gives a result that is wrong either way.

**Effect:** `שלום USA.` gives `akuo USA.`, `שלום A,` gives `akuo A,`, `שלום I'm` gives `akuo I'צ`.

## D25. Setting for the primary layout

**Decision:** A `primary_layout` setting, like `secondary_layout`: an HKL in hex or `auto`. `auto` takes the first English layout in the list, the same rule `secondary_layout = "auto"` uses for the non-English side.

| Option | For | Against |
|---|---|---|
| **Setting** | An explicit choice; no guessing when two English layouts are installed | One more setting and a little code for a case most machines do not have |
| Active English layout at the press, else the first in the list | No setting | The map can change between presses depending on which English layout was active |
| Always the first in the list | Simplest | Someone who types on UK English gets the US mapping for the keys that differ |

**Why:** An explicit choice is more predictable than a guess.

## D26. Layout list read at startup and on reload

**Decision:** Bavel reads the installed layouts and builds the maps at startup and on "Reload settings", and at no other time. A layout added while Bavel runs is used after a reload or a restart. Changes FR-2.1, FR-2.7 and the "Layouts added or removed while running" row of 7.2.

| Option | For | Against |
|---|---|---|
| **Startup and reload only** | Simplest; no CPU at idle | A new layout needs a manual reload |
| Compare the list on every press and when the tray menu opens | New layouts picked up without the user doing anything | More code paths; the FR-2.5 warning still updates only at those moments |
| Also on `WM_SETTINGCHANGE` | Could update at once | Not known to be sent when a layout is added; needs testing |

**Why:** Adding a layout is rare. Windows sends no reliable notice for it, and idle CPU must stay at 0%.

## D27. Paste wait: measure before changing

**Status:** Superseded by [D40](#d40-delayed-rendering-for-the-paste): a test failed.

**Decision:** Build the wait of 5.3 step 11 as the spec describes (`paste_settle_ms`, then until `GetOpenClipboardWindow` is null). Test it in Chrome, Word and Outlook. If a target pastes the old clipboard, switch to delayed rendering and record a new decision.

| Option | For | Against |
|---|---|---|
| **The spec's method, test, then decide** | Simple; already specified | `GetOpenClipboardWindow` being null does not prove the target has read the clipboard yet |
| Delayed rendering from the start | Bavel puts `CF_UNICODETEXT` with a null handle, and Windows sends `WM_RENDERFORMAT` at the moment the target reads it. An exact signal | The owner window must process messages during the wait; a clipboard monitor that reads at once can fire the signal early |

**Why:** Build the simpler method first and switch only when a test fails.

## D28. `embed-resource` for the exe resources

**Decision:** `embed-resource` is allowed as a build dependency. It compiles an `.rc` file with the file icon, the manifest and the version information into `bavel.exe`.

| Option | For | Against |
|---|---|---|
| **`embed-resource`** | Standard way; one `.rc` file for icon, manifest and version | One more build crate (it does not reach the exe) |
| Call `rc.exe` from `build.rs` | No crate | Finding the Windows SDK by hand is code to maintain |
| No file icon | Nothing to build | The exe shows the default Windows icon in Explorer and Task Manager |

**Why:** A build-time crate adds nothing to the exe and saves maintaining SDK lookup code.

## D29. `proptest` for tests

**Decision:** `proptest` is allowed as a dev dependency of `bavel-core` only, for the property tests of 7.3.

**Why:** 7.3 already requires property tests. A dev dependency does not reach the exe, and `proptest` shrinks a failing case to a short one.

## D30. Poll for the layout switch

**Decision:** After posting `WM_INPUTLANGCHANGEREQUEST` (FR-6.2), check `GetKeyboardLayout` every 5 ms, up to 50 ms, and continue as soon as the layout changed.

**Why:** The spec forbids fixed sleeps (section 5). This is the same pattern as the modifier wait of FR-1.7.

## D31. Unknown elevation counts as elevated

**Decision:** When Bavel cannot read the target process's elevation (`OpenProcess` or `OpenProcessToken` fails, for example on a protected process), it behaves as for an elevated window (FR-8.2): no keys, no clipboard change. The failure goes to the log.

| Option | For | Against |
|---|---|---|
| **Treat as elevated** | No keys sent to a window that would drop them anyway; clipboard untouched | A window that would have worked is skipped; rare |
| Try anyway | Works if the window was not elevated | If it was, up to 300 ms of waiting for nothing |

**Why:** Doing nothing is the safe outcome, and it is what FR-8.2 already does.

## D32. Look up in the other map when the direction map has no entry

**Status:** Accepted on 2026-12-02.

**Found:** Appendix B requires a lone `` ` `` to become `;`. A string with no letters converts secondary to primary (FR-5.2), and FR-5.3 says a character missing from the map of its direction stays unchanged. The Hebrew layout never types `` ` ``, so the secondary-to-primary map has no entry for it, and the two rules together give `` ` ``, not `;`.

**Implemented:** `LayoutMap::lookup` tries the map of the character's direction, then the other map, then leaves the character unchanged.

| Option | For | Against |
|---|---|---|
| **Fall back to the other map** | Matches appendix B. Faithful to the key: a character only one layout types was typed in that layout | A small change to FR-5.3 |
| Keep FR-5.3 as written | No change to the spec | Appendix B row `` ` `` fails; the backtick stays unchanged |

With US and Hebrew the fallback changes only characters that one layout types and the other does not, such as `` ` ``. No other appendix B row changes.

**To undo:** remove the second lookup in `LayoutMap::lookup` and change the appendix B row.

## D33. Round-trip property excludes text that converts to no letters

**Status:** Accepted on 2026-12-02. Tests only, no behavior change.

**Found:** SPEC 7.3 says `convert(convert(s)) == s` for any string made only of letters of one layout. `ף`, `ת` and `ץ` sit on keys that type punctuation in English (`;`, `,`, `.`). A string made only of them converts to punctuation with no letters, and FR-5.2 converts a string with no letters as secondary to primary, so `ף` gives `;` and then `` ` ``.

**Implemented:** the Hebrew round-trip property skips strings made only of those three letters. The English one is unchanged: `q` and `w` become `/` and `'`, which convert back.

## D34. `windows` crate pinned to 0.61.3

**Status:** Accepted on 2026-12-02.

The newest release on 2026-12-02 is 0.101.0. The code is written against 0.61.3, whose API was known in detail when the work started, and pinned with `=`. Upgrading is mechanical work (signatures move between releases) and does not change behavior.

## D35. Hidden top-level window instead of a message-only window

**Status:** Accepted on 2026-12-02.

SPEC 5.2 says the main window is message-only (`HWND_MESSAGE`). Message-only windows do not receive broadcast messages, so the tray icon would not come back after Explorer restarts (`TaskbarCreated`), and the tray menu needs a window that can be foreground. Bavel uses a hidden `WS_POPUP` window with `WS_EX_TOOLWINDOW`: never shown, not in the taskbar or Alt+Tab. The worker's clipboard window stays message-only.

## D36. How a hex layout setting matches an installed layout

**Status:** Accepted on 2026-12-02.

SPEC 6.1 gives `"00000409"` and `"0000040D"` as examples of `primary_layout` and `secondary_layout`, but the Hebrew layout installed on the test machine is HKL `F03D040D` (Hebrew Standard 2018), which matches neither exactly. Bavel first compares the low 32 bits of each installed HKL with the value. If none matches and the value's high word is 0, it takes the first installed layout with that LANGID, so `"0000040D"` picks the Hebrew layout. A value that matches nothing, or a layout of the wrong kind (a non-English primary), falls back to `auto`.

## D37. Drop a trailing line break from the line selection

**Status:** Accepted on 2026-12-02.

**Found in simulation:** in a RichEdit control (WordPad, many Win32 apps), Home + Shift+End on a line that is not the last also selects the paragraph mark. The copied text ends with `\r\n`, and pasting the converted text over that selection joins the line with the next one.

**Implemented:** in the default profile only, when the line copied after Home + Shift+End ends with a line break, Bavel sends Shift+Left and copies again. If the copy is now the line without the break, it continues with that. Otherwise (a right-to-left paragraph moves the other way) it tries Shift+Right twice, and if that fails too it goes back to the original selection. Each check is one more copy, about 20 ms. Word keeps its own rule (FR-4.2).

| Option | For | Against |
|---|---|---|
| **Shrink and verify** | Works whichever way the paragraph runs | Up to three more copies on such lines |
| Paste the result with the line break | No extra keys | RichEdit dropped the break when tested |
| Do nothing | As specified | Joins two lines; the user has to fix it by hand |

## D38. `BAVEL_HOME` for tests

**Status:** Accepted on 2026-12-02.

When the `BAVEL_HOME` environment variable is set, Bavel keeps its settings, log and `probe.csv` there instead of `%APPDATA%\Bavel`, and its first run does not turn on "Start with Windows". The simulation tests use this so they never touch the user's settings or the Run value. Without the variable nothing changes.

## D39. Menu commands reachable by `WM_COMMAND`

**Status:** Accepted on 2026-12-02.

The tray menu uses `TPM_RETURNCMD`. The main window also runs a menu command when it receives `WM_COMMAND` with the command id (100 to 107) and `lParam` 0. Only processes on the same desktop at the same or higher integrity can post it. The simulation tests use it to toggle, open the hotkey dialog, reload and exit.

## D40. Delayed rendering for the paste

**Status:** Accepted on 2026-12-02. The switch follows D27 ("delayed rendering if a test fails").

**Found in simulation:** Word pasted the sentinel the harness had put on the clipboard, not the converted text. Word read the clipboard after `GetOpenClipboardWindow` was already null, so Bavel restored the old content first. This is the risk D27 named.

**Implemented:** Bavel puts `CF_UNICODETEXT` on the clipboard with a null handle. Windows asks Bavel's clipboard window for the text (`WM_RENDERFORMAT`) at the moment a program reads it, and Bavel logs which program that was. After Ctrl+V Bavel waits until the text is requested, then for the clipboard to be closed and `paste_settle_ms`, then restores. If the text was requested before Ctrl+V (a clipboard monitor), it falls back to the old wait. Measured: Edit, RichEdit, Notepad and Chrome request the text 1 to 6 ms after Ctrl+V; Word and Excel 50 to 110 ms.

`paste_max_wait_ms` is now the longest wait for the target to ask, and its default goes from 500 to 2000. The wait ends as soon as the target asks, so the default costs nothing in the normal case. When a target takes longer than the limit, restoring early brings the bug back.

## D41. Caps Lock and Print Screen dropped from the hotkeys

**Status:** Applied per FR-1.4, which says to drop a key that cannot be used cleanly.

| Key | Result on Windows 11, 2026-12-02 |
|---|---|
| Caps Lock | Registers, and a press converts, but the Caps Lock state still toggles |
| Print Screen | `RegisterHotKey` fails: Windows 11 keeps it for the screen capture tool |

Both are gone from the allowed list (`F1` to `F12`, Insert, Pause, Scroll Lock). A settings file that names them gets the default and a tray message.

## D42. Word paragraph mark checked with a copy

**Status:** Accepted on 2026-12-02. Replaces the arrow choice of FR-4.2.

**Found in simulation:** with no selection in Word, the conversion joined the line with the next paragraph. Word's "smart paragraph selection" adds the paragraph mark when a selection covers a whole paragraph, and the mark does not show in the copied text. FR-4.2 drops it with Shift+Left when the layout is English and Shift+Right otherwise. The arrow direction follows the paragraph direction, though, and a Hebrew Office makes new paragraphs right-to-left, so with English text Shift+Left extended the selection into the next paragraph.

**Implemented:** after Home and Shift+End, Bavel presses Shift+Left and copies again. The same text means only the mark was dropped. One character less means there was no mark, so the step is undone. A longer text means the step went the other way, so it is undone and Shift+Right is tried the same way. This adds two or three copies, about 100 ms in Word.

## D43. Excel: commit the cell, copy it, paste into it

**Status:** Accepted on 2026-12-02. The SPEC 5.5 fallback, built because the acceptance test failed (D12), with one change.

**Found in simulation:** in a right-to-left sheet in edit mode, Home did not reach the start of the cell text, so only the last word was converted.

**Implemented (profile `Excel`, process `EXCEL.EXE`):** Ctrl+Enter commits the cell and leaves it selected; Ctrl+C copies the whole cell; the result is pasted into the selected cell, which replaces its content. The first plan was to type the text with `KEYEVENTF_UNICODE`, but synthetic Unicode typing proved unreliable in the simulation (the Windows 11 Notepad dropped and repeated characters), while the paste path is the one already tested. When more than one cell is selected (the copy holds a tab or a line break), Bavel converts nothing.

## D44. `Clipboard Viewer Ignore` format

**Status:** Accepted on 2026-12-02.

**Found in simulation:** with the clipboard manager Ditto running, Ditto read Bavel's temporary text about 100 ms after it was written, and while Ditto had the clipboard open, the target's paste failed silently. Ditto does not look at the three formats of 5.3 step 9. It does skip any clipboard content that carries the registered format `Clipboard Viewer Ignore`, a convention other tools (KeePass among them) also use. Bavel now adds it next to the other three.

## D45. Longer wait before restoring in Office

**Status:** Accepted on 2026-12-02.

**Found in simulation:** Word asked for the text about 60 ms after Ctrl+V, yet pasted the restored clipboard. Office reads the clipboard more than once around a paste (its own clipboard monitor), so the first request is not always the paste. For Word, Excel, Outlook, PowerPoint and OneNote, Bavel waits 300 ms more after the text is requested before restoring. After this change every Word and Excel scenario passed. A conversion in Word takes about 500 to 850 ms, against the 7.1 goal of 250 ms. Reliability wins (D18).

## D46. `CF_LOCALE` set with the converted text

**Status:** Accepted on 2026-12-02.

**Found in simulation (release build):** once in Word, `שלום` was pasted as `????`. A program that asks for ANSI text (`CF_TEXT`) gets it converted by Windows from `CF_UNICODETEXT` with the code page of `CF_LOCALE`. When the writer sets no `CF_LOCALE`, Windows takes the writing thread's input language, which is English on Bavel's worker thread, and Hebrew letters have no code in code page 1252.

**Implemented:** Bavel sets `CF_LOCALE` with the converted text: the LANGID of the secondary layout when the result has any of its letters, of the primary layout otherwise. Afterwards Word passed 12 of 12 runs.

## D47. Diagnostics file `events.jsonl`

**Status:** Accepted on 2026-12-02, before Bavel went into daily use: everything Bavel does on the machine should go to a file, so problems can be found and investigated later.

**Implemented:**

| Part | What it does |
|---|---|
| `events.jsonl` next to the settings | One JSON line per event. A press records the app, window classes, profile, layout before, whether there was a selection, the length of the text, the outcome, the time of each step, which program read the converted text, every log message at debug level or above during the press, and `repeat_s` when the same window got another press within 10 s (a hint that the first did not do what was wanted). Start, reload, hotkey change, hotkey failure and exit get their own lines |
| Rotation | At 5 MB; three files are kept (`events.jsonl`, `events.1.jsonl`, `events.2.jsonl`) |
| `bavel --report [days]` | Count, average and slowest time per app and outcome, and the events worth a look |
| `log_level` default | `info` instead of `warn`, so `bavel.log` has one line per press |

**Privacy:** the converted text is never written to `events.jsonl`, only its length. Only `log_level = "trace"` writes text, to `bavel.log`, and the settings file says so.

| Option | For | Against |
|---|---|---|
| **Separate JSON lines file** | Easy to read by a program; one line per press; independent of the log level | One more file |
| Only raise the log level | No new code | Free text is harder to analyze; debug lines would be lost at `info` |

## D48. Settings window, and a left click that opens the menu

**Status:** Accepted on 2026-12-03: a proper window for the settings, and a left click on the tray icon that shows the menu instead of turning Bavel off.

**Left click:** both buttons now open the same menu. "פעיל" in the menu still turns Bavel on and off.

**The window:** plain Win32 with Common Controls 6 (the manifest already asks for it), so no new crate. It is right to left, Segoe UI, and scaled per monitor (`WM_DPICHANGED`). It saves through the same file and the same reload path as "Reload settings", so the file stays the single source of the settings. Menu command 107 opens it.

| Option | For | Against |
|---|---|---|
| **Native Win32 window** | No new dependency; small binary; matches the rest of the app | More layout code by hand |
| WebView2 page | Easier to style | Needs the WebView2 runtime and a crate outside the allowed list (5.6); slower to open |
| Keep editing the file in Notepad | Nothing to build | Easy to break the file; no check of the values |

## D49. Log settings and computer name

**Status:** Accepted on 2026-12-03, to run Bavel on a second computer and collect its logs too.

**Implemented:**

| Setting or change | What it does |
|---|---|
| `diagnostics = true` | Turns `events-<computer>.jsonl` on or off. `bavel-<computer>.log` keeps following `log_level` |
| `log_folder = ''` | The folder for both files. Empty means the folder of `config.toml`. Environment variables are expanded, so `'%OneDrive%\Bavel-logs'` works on any computer. Written as a TOML literal string in single quotes, where a backslash is just a backslash; a hand-edited `'C:\Logs'` stays correct. A folder that cannot be created falls back to the default and the tray says so |
| Computer name in file names | `bavel-<computer>.log`, `events-<computer>.jsonl`. Several computers can write to one synced folder without overwriting each other; every events line also carries `"pc"` |
| `bavel --report` | Reads every `events*.jsonl` in the log folder, including the `events.jsonl` of v1.0.0, and groups by computer |

| Option | For | Against |
|---|---|---|
| **A synced folder chosen in the settings** | No network code in Bavel (FR-7.4 stays true); a sync service such as OneDrive does the transport | Needs a synced folder on both computers |
| Bavel uploads the logs | Works without a shared folder | Network access, a server, credentials: against FR-7.4 |
| Copy the files by hand | Nothing to build | Easy to forget |

## D50. An installer in the release

**Status:** Accepted on 2026-12-03: the release should give a setup file that does the whole job, like other Windows software, instead of a bare exe to copy into a folder by hand. This replaces "no installer" in SPEC 6.3.

**Implemented:** `installer/bavel.iss` (Inno Setup 6) and `.github/workflows/release.yml`. A tag `vX.Y.Z` builds `bavel.exe` and `Bavel-Setup-X.Y.Z.exe` and attaches both to the release. The workflow stops if the tag and the version in `Cargo.toml` differ.

| Part | What it does |
|---|---|
| Per user | `PrivilegesRequired=lowest`: no admin prompt; installs to `%LOCALAPPDATA%\Programs\Bavel\`, where v1.0.0 was installed by hand, so it upgrades that copy in place |
| Upgrade | Closes a running Bavel through its Exit command (`WM_COMMAND` 106 to `Bavel.Main`, D39) before replacing the file, then offers to start it |
| Shortcuts | Start menu always; desktop only if the user ticks it |
| Uninstall | Listed in Apps. Closes Bavel, removes the program, its shortcuts and the Run value; keeps `%APPDATA%\Bavel` |
| Start with Windows | A task on the wizard, ticked by default, writes the same Run value Bavel writes. Bavel alone would not be enough: it turns the value on only when it creates the settings file, so a reinstall over kept settings would lose it |
| Language | The Hebrew wizard that ships with Inno Setup |

The installer is not signed, so SmartScreen warns on the first download ("Windows protected your PC", then "More info" and "Run anyway"). A code-signing certificate would remove that and costs money every year.

| Option | For | Against |
|---|---|---|
| **Inno Setup** | Small script, per-user install, Hebrew wizard, free, common on Windows | One more build tool (on the runner, installed by the workflow when missing) |
| MSI with WiX | The format IT departments deploy | More XML, a Rust tool (`cargo-wix`) outside the allowed list, no gain for a per-user tool |
| `bavel.exe` installs itself on first run | No second file | Unusual behaviour for an exe; uninstall entry and shortcuts would all be hand-written code |

## D51. The app icon

**Status:** Accepted on 2026-12-03. The Bavel logo (white `אA` on a rounded magenta-to-violet tile) is used everywhere the app needs an icon. A first version, white on flat blue, was replaced the same day. It replaces the tray icons Bavel drew at runtime (a white `ב` or `!` on a colored square).

**Implemented:** `docs/tools/make-icons.py` (Pillow) builds every file from `crates/bavel/res/bavel.png`. The source has black corners outside the rounded tile; the script makes them transparent and fills the edge pixels with the tile's own color, so no dark fringe shows at small sizes. The tray states keep their colors: the off icon is the logo in gray, the warning icon is the logo with its hue turned to orange. The letters stay white in all three.

| Where | File | Background |
|---|---|---|
| Exe in Explorer, Start menu and desktop shortcuts, Apps list, settings window, About box | `bavel.ico`, resource 1 | The logo as given |
| Tray, Bavel off | `bavel-off.ico`, resource 2 | Gray copy |
| Tray, warning (FR-2.5) | `bavel-warn.ico`, resource 3 | Orange copy |
| Setup exe | `SetupIconFile`, the same `bavel.ico` | The logo as given |
| Setup wizard header and finish page | `installer/wizard-*.bmp`, 100%, 150% and 200% | The tile on white |
| README | `docs/assets/bavel-logo.png` | The tile, transparent corners |

Each `.ico` holds 16 to 256 px. The tray and the settings window load the icons with `LoadIconMetric`, which picks the size for the current DPI. Warnings keep the system warning icon in the message box.

| Option | For | Against |
|---|---|---|
| **Icons as resources, built by a script** | The logo at every size; one source file | Pillow is needed to rebuild them (not to build Bavel) |
| Keep drawing the tray icons at runtime | No icon files | Cannot draw the logo; the tray would not match the exe |
| Logo for every state, with an overlay for off and warning | One look | A badge covers most of a 16 px icon |
