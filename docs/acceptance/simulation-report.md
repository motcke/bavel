# Simulation test report

Written by `bavel-sim` (crates/bavel-sim). Each row drove a real window with synthetic input, pressed the hotkey (F10 in these runs), and checked the text, the clipboard and the keyboard layout afterwards.

| | |
|---|---|
| Bavel | `target\release\bavel.exe` |
| Layouts | primary 04090409, secondary F03D040D |
| Result | 49 passed, 0 failed, 1 informational |
| Duration | 93 s |

| Area | Scenario | Result | Detail |
|---|---|---|---|
| Edit window | selection only | pass | "hello akuo world" -> "hello שלום world"; Converted; Bavel 94 ms, hotkey to log 102 ms; layout HE |
| Edit window | line without selection | pass | "akuo nv bannk?" -> "שלום מה נשממל?"; Converted; Bavel 402 ms, hotkey to log 427 ms; layout HE |
| Edit window | hebrew line to english | pass | "שלום, מה שלומך?" -> "akuo' nv akunl?"; Converted; Bavel 400 ms, hotkey to log 423 ms; layout EN |
| Edit window | middle line of three | pass | "first line\nakuo nv bannk\nlast line" -> "first line\nשלום מה נשממל\nlast line"; Converted; Bavel 411 ms, hotkey to log 435 ms; layout HE |
| Edit window | mixed text both directions | pass | "hello שלום" -> "יקךךם akuo"; Converted; Bavel 391 ms, hotkey to log 429 ms; layout EN |
| Edit window | caps lock text | pass | "AKUO" -> "שלום"; Converted; Bavel 407 ms, hotkey to log 432 ms; layout HE |
| Edit window | acronym kept | pass | "שלום USA." -> "akuo USA."; Converted; Bavel 409 ms, hotkey to log 432 ms; layout EN |
| RichEdit window | selection only | pass | "hello akuo world" -> "hello שלום world"; Converted; Bavel 88 ms, hotkey to log 127 ms; layout HE |
| RichEdit window | line without selection | pass | "akuo nv bannk?" -> "שלום מה נשממל?"; Converted; Bavel 418 ms, hotkey to log 425 ms; layout HE |
| RichEdit window | hebrew line to english | pass | "שלום, מה שלומך?" -> "akuo' nv akunl?"; Converted; Bavel 445 ms, hotkey to log 468 ms; layout EN |
| RichEdit window | middle line of three | pass | "first line\nakuo nv bannk\nlast line" -> "first line\nשלום מה נשממל\nlast line"; Converted; Bavel 460 ms, hotkey to log 467 ms; layout HE |
| RichEdit window | mixed text both directions | pass | "hello שלום" -> "יקךךם akuo"; Converted; Bavel 386 ms, hotkey to log 423 ms; layout EN |
| RichEdit window | caps lock text | pass | "AKUO" -> "שלום"; Converted; Bavel 414 ms, hotkey to log 438 ms; layout HE |
| RichEdit window | acronym kept | pass | "שלום USA." -> "akuo USA."; Converted; Bavel 399 ms, hotkey to log 407 ms; layout EN |
| Edit window | second press converts back | pass | "שלום מה נשממל?" -> back; Converted; Bavel 420 ms, hotkey to log 443 ms; layout EN |
| Edit window | nothing to convert (digits) | pass | Unchanged, no paste, clipboard restored |
| Edit window | empty line | pass | NoText, clipboard restored |
| Clipboard | text restored | pass | identical after the press, formats [13, 16, 1, 7] |
| Clipboard | image restored | pass | identical after the press, formats [8, 17] |
| Clipboard | file list restored | pass | identical after the press, formats [15] |
| Clipboard | empty clipboard stays empty | pass | identical after the press, formats [] |
| Clipboard | history exclusion formats are set | pass | formats on the temporary clipboard: 13, 16, ExcludeClipboardContentFromMonitorProcessing, CanIncludeInClipboardHistory, CanUploadToCloudClipboard, Clipboard Viewer Ignore, 1, 7 |
| Hotkey | press while busy is ignored | pass | second press logged as busy, one conversion |
| Hotkey | waits for a held Shift (FR-1.7) | pass | Shift held 300 ms, then released; Converted; Bavel 714 ms, hotkey to log 428 ms; layout HE |
| Tray | disable and enable | pass | no conversion while disabled; setting saved |
| Tray | start with Windows toggles the Run value | pass | created "<repo>\target\release\bavel.exe", then removed |
| Tray | second instance shows a message and exits | pass | message box shown, exit code 1, first instance still running |
| Not touched | elevated Notepad (FR-8.2) | pass | posted WM_HOTKEY (synthetic F10 is blocked by UIPI); outcome Elevated; clipboard untouched (elevation Yes) |
| Not touched | terminal (FR-8.1) | pass | CASCADIA_HOSTING_WINDOW_CLASS (BavelSimTerminal): outcome Terminal, nothing sent, clipboard untouched, the terminal is still open |
| Notepad | selection only | pass | "hello akuo world" -> "hello שלום world"; Converted; Bavel 122 ms, hotkey to log 156 ms; layout HE |
| Notepad | line without selection | pass | "akuo nv bannk?" -> "שלום מה נשממל?"; Converted; Bavel 466 ms, hotkey to log 496 ms; layout HE |
| Notepad | hebrew line to english | pass | "שלום, מה שלומך?" -> "akuo' nv akunl?"; Converted; Bavel 468 ms, hotkey to log 502 ms; layout EN |
| Notepad | middle line of three | pass | "first line\nakuo nv bannk\nlast line" -> "first line\nשלום מה נשממל\nlast line"; Converted; Bavel 483 ms, hotkey to log 511 ms; layout HE |
| Notepad | 50-character line, 5 presses (7.1) | pass | Bavel times [464, 435, 0, 455, 447] ms, average 360 ms, worst 464 ms |
| Chrome | textarea selection | pass | "hello akuo world" -> "hello שלום world"; Converted; Bavel 107 ms, hotkey to log 117 ms; layout HE |
| Chrome | textarea line | pass | "first line\nakuo nv bannk\nlast line" -> "first line\nשלום מה נשממל\nlast line"; Converted; Bavel 421 ms, hotkey to log 434 ms; layout HE |
| Chrome | input field, hebrew to english | pass | "שלום, מה שלומך?" -> "akuo' nv akunl?"; Converted; Bavel 419 ms, hotkey to log 447 ms; layout EN |
| Chrome | contenteditable | pass | "akuo nv bannk?" -> "שלום מה נשממל?"; Converted; Bavel 431 ms, hotkey to log 460 ms; layout HE |
| Chrome | password field: nothing copied, nothing changed | pass | outcome NoText; clipboard restored |
| Chrome | 50-character line, 5 presses (7.1) | pass | Bavel times [418, 406, 399, 0, 388] ms, average 322 ms |
| Word | english paragraph, no selection | pass | "akuo nv bannk?\nsecond paragraph" -> "שלום מה נשממל?\nsecond paragraph"; Bavel 904 ms, wall 934 ms; paragraph mark kept |
| Word | hebrew paragraph, no selection | pass | "first\nשלום, מה שלומך?" -> "first\nakuo' nv akunl?"; Bavel 869 ms, wall 897 ms; paragraph mark kept |
| Word | selection | pass | "hello akuo world" -> "hello שלום world"; Bavel 557 ms, wall 591 ms; paragraph mark kept |
| Word | 50-character line (7.1) | pass | "akuo nv bannk? vnjhr 1/5 hhh akuo nv bannk? abcdef" -> "שלום מה נשממל? המחיר 1.5 ייי שלום מה נשממל? שנבגקכ"; Bavel 856 ms, wall 902 ms; paragraph mark kept |
| Excel | cell in edit mode (decides 5.5) | pass | cell in edit mode: "שלום מה נשממל?"; Bavel 617 ms, through the Excel profile (commit, copy the cell, paste into it; D43) |
| Hotkey dialog | change to Pause, works now and after restart | pass | dialog saved Pause. Now: "akuo" -> "שלום"; Converted; Bavel 393 ms, hotkey to log 422 ms; layout HE. After restart: "guko" -> "עולם"; Converted; Bavel 405 ms, hotkey to log 444 ms; layout HE |
| Hotkey dialog | taken key: message, dialog, no crash | pass | failure logged, dialog opened, Bavel kept running, F10 back after reload |
| Performance | idle (7.1) | info | CPU over 5 s idle: 0 ms; working set 15.4 MB; private bytes 2.2 MB |
| Probe | bavel probe writes one row per press (FR-9) | pass | 2 rows; text and clipboard untouched. Sample: 1796193930,bavel-sim.exe,25533,ok,492,ok,689,ranges=1,811,len=4,3893,len=13,15456,true,14826,len=4 |
| Uninstall | --uninstall removes the Run value and the folder | pass | Run value: removed; Settings folder %TEMP%\bavel-sim-15456\uninstall-home: removed |
