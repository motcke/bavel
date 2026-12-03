# UI Automation measurements for v2

`bavel probe` (FR-9) ran on 2026-12-02 on a Windows 11 machine (release build), driven by `bavel-sim probe-apps`: three presses with the first word selected and three with the caret inside the line and nothing selected, in each application. The line holds 28 characters. Raw rows: [uia-probe.csv](uia-probe.csv). Times are microseconds; ranges cover the six presses, and "first" is the first UI Automation query to that process.

## Results

| Application | Focused element | TextPattern | Selection range | Selection text | Caret line text | Clipboard copy (Ctrl+C until the clipboard changes) |
|---|---|---|---|---|---|---|
| Notepad (Windows 11) | 1,650 to 2,550 (first 14,350) | 50 to 80 | 70 to 330 | 45 to 485; length 4 selected, 0 not | 210 to 300; full line, length 28 | 9,600 to 11,600 selected; none at all without a selection (300 ms timeout) |
| Chrome (textarea) | 1,340 to 2,260 (first 14,050) | 70 to 360 | 85 to 290 | 65 to 360; length 4 selected, 0 not | 320 to 1,110; full line, length 28 | 9,900 to 12,100 selected; none without a selection |
| Word | 2,050 to 4,370 (first 32,590) | 95 to 110 (first 980) | 145 to 160 (first 2,510) | 105 to 135 (first 1,460) | 450 to 500 (first 1,110); full line, length 28 | none without a selection (all six presses had none, see the note) |
| VS Code | 1,560 to 2,790 (first 6,480) | first query: no TextPattern; then 55 to 260 | 60 to 260 | always length 0, even with a selection | always length 1 | 10,200 to 12,200; without a selection it copies the whole line (30 characters), as FR-8.3 says |

Note on Word: the harness selects with Shift+Right after Ctrl+Home, which selects nothing in a right-to-left paragraph, so every Word press ran without a selection. The selection reading in Word is still to measure.

## What this says about v2

| Finding | Consequence |
|---|---|
| In Notepad, Chrome and Word, UI Automation answers "is there a selection" and "what is the caret line" in about 0.1 to 1 ms after the first query (14 to 33 ms) | v2 can skip the 300 ms copy timeout on a line without a selection, which is most of the time a conversion takes today (about 440 ms in Notepad and Chrome, see [the acceptance page](../acceptance/v1.md)) |
| The caret line text came back whole (28 of 28 characters) in all three | UI Automation can read the line; Bavel still needs keys to select and replace it |
| VS Code turns on its accessibility support only after the first query, and even then returns a selection of length 0 and a line of length 1 | VS Code stays on the clipboard path in v2. Its known limit (FR-8.3) remains unless the user keeps `editor.emptySelectionClipboard` off |
| Every call stayed far below the 500 ms timeout (the slowest was 32.6 ms, Word's first query) | The timeouts of FR-9.3 cost nothing in these applications |

A sensible v2 is a hybrid: ask UI Automation whether there is a selection and what the line is, use the answer when TextPattern is there and the result is plausible (a selection length above 0, a line longer than 1 character), and fall back to today's clipboard path otherwise.
