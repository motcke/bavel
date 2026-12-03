//! The conversion flow (SPEC 5.3), run on its own thread (FR-1.8).
//!
//! The worker thread owns the clipboard window and runs a message loop, so it
//! answers `WM_DESTROYCLIPBOARD` and friends while idle (see
//! `bavel_win::util::pump_sleep`). The main thread starts a job by posting
//! `WM_APP_JOB` to the thread; a press while busy is dropped by the main thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bavel_core::{convert, Direction, LayoutMap};
use bavel_win::apps::Profile;
use bavel_win::clipboard::{self, Backup, Clipboard};
use bavel_win::focus::{self, FocusInfo};
use bavel_win::input::{
    self, KEY_A, KEY_C, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_V, MOD_CTRL, MOD_SHIFT,
};
use bavel_win::layout_pair::{self, is_english, Pair};
use bavel_win::layouts;
use bavel_win::switch_layout::{self, SwitchMethod};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, PostMessageW, TranslateMessage, MB_OK, MSG,
    PM_NOREMOVE, WM_APP,
};

use crate::config::Settings;

pub const WM_APP_JOB: u32 = WM_APP + 1;
pub const WM_APP_DONE: u32 = WM_APP + 2;
pub const WM_APP_QUIT_WORKER: u32 = WM_APP + 3;

/// Layout data built at startup and on "Reload settings" (FR-2.1, FR-2.7).
#[derive(Default)]
pub struct Engine {
    pub installed: Vec<u64>,
    pub pair: Option<Pair>,
    /// One map per installed non-English layout, paired with the primary layout.
    pub maps: HashMap<u64, LayoutMap>,
}

impl Engine {
    pub fn build(settings: &Settings) -> Self {
        let installed = layouts::installed();
        let pair = layout_pair::choose(&installed, settings.primary(), settings.secondary()).ok();
        let mut maps = HashMap::new();
        if let Some(p) = pair {
            for &h in installed.iter().filter(|&&h| !is_english(h)) {
                maps.insert(h, layouts::build_map(p.primary, h));
            }
        }
        Self {
            installed,
            pair,
            maps,
        }
    }
}

pub struct Shared {
    pub settings: Settings,
    pub engine: Engine,
    pub probe_mode: bool,
}

/// What happened on one press. Logged, and the code is sent back to the main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Converted = 1,
    NoFocus = 2,
    Terminal = 3,
    Elevated = 4,
    NoPair = 5,
    ClipboardBusy = 6,
    NoText = 7,
    Unchanged = 8,
    FocusChanged = 9,
    Probed = 11,
}

pub struct Worker {
    pub thread_id: u32,
    pub busy: Arc<AtomicBool>,
}

impl Worker {
    pub fn spawn(shared: Arc<Mutex<Shared>>, main_hwnd: HWND) -> Worker {
        let busy = Arc::new(AtomicBool::new(false));
        let busy2 = busy.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let main = main_hwnd.0 as usize;
        std::thread::Builder::new()
            .name("bavel-worker".into())
            .spawn(move || {
                let main_hwnd = HWND(main as *mut _);
                unsafe {
                    // Create the message queue before telling the main thread our id.
                    let mut m = MSG::default();
                    let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
                    let _ = tx.send(GetCurrentThreadId());
                }
                run(shared, busy2, main_hwnd);
            })
            .expect("spawn worker");
        let thread_id = rx.recv().unwrap_or(0);
        Worker { thread_id, busy }
    }
}

fn run(shared: Arc<Mutex<Shared>>, busy: Arc<AtomicBool>, main_hwnd: HWND) {
    let clip = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            log::error!("worker: clipboard window: {e}");
            return;
        }
    };
    let mut probe = None;
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.is_invalid() && msg.message == WM_APP_JOB {
                let (settings, probe_mode) = {
                    let s = shared.lock().unwrap();
                    (s.settings.clone(), s.probe_mode)
                };
                let outcome = if probe_mode {
                    let p = probe.get_or_insert_with(bavel_win::probe::Probe::new);
                    crate::probe_run::run(p, &clip, &settings);
                    Outcome::Probed
                } else {
                    convert_once(&clip, &shared, &settings)
                };
                busy.store(false, Ordering::SeqCst);
                let _ = PostMessageW(
                    Some(main_hwnd),
                    WM_APP_DONE,
                    WPARAM(outcome as usize),
                    LPARAM(0),
                );
                continue;
            }
            if msg.hwnd.is_invalid() && msg.message == WM_APP_QUIT_WORKER {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Step timings for the log line.
#[derive(Default)]
struct Timings {
    start: Option<Instant>,
    marks: Vec<(&'static str, u128)>,
}

impl Timings {
    fn new() -> Self {
        Self {
            start: Some(Instant::now()),
            marks: Vec::new(),
        }
    }
    fn mark(&mut self, name: &'static str) {
        let t = self.start.map(|s| s.elapsed().as_micros()).unwrap_or(0);
        self.marks.push((name, t / 1000));
    }
    fn total_ms(&self) -> u128 {
        self.start.map(|s| s.elapsed().as_millis()).unwrap_or(0)
    }
    fn line(&self) -> String {
        self.marks
            .iter()
            .map(|(n, t)| format!("{n}={t}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn copy(seq_before: u32, settings: &Settings, clip: &Clipboard) -> Option<String> {
    input::send_combo(&[MOD_CTRL], KEY_C);
    if !clipboard::wait_sequence_change(seq_before, Duration::from_millis(settings.copy_timeout_ms))
    {
        return None;
    }
    match clip.read_text() {
        Ok(Some(t)) if !t.is_empty() => Some(t),
        _ => None,
    }
}

fn select_line(profile: Profile) {
    match profile {
        Profile::Acrobat => {
            input::send_combo(&[MOD_CTRL], KEY_A);
        }
        // Word: FR-4.2 chose Shift+Left or Shift+Right by the keyboard layout, but
        // the arrow direction follows the paragraph direction, and a Hebrew Office
        // makes new paragraphs right-to-left. Word now gets the same verified
        // line-break drop as the default profile (D42).
        _ => {
            input::send_combo(&[], KEY_HOME);
            input::send_combo(&[MOD_SHIFT], KEY_END);
        }
    }
}

/// Decision D42. Word's "smart paragraph selection" adds the paragraph mark to
/// a selection that covers a whole paragraph, and the mark does not show in
/// the copied text. Pasting over it joins the paragraph with the next one. The
/// original dropped it with Shift+Left or Shift+Right chosen by the keyboard
/// layout (FR-4.2), but the arrow direction follows the paragraph direction.
/// Here one step is tried and checked with a copy:
/// same text means only the mark was dropped; one character less means there
/// was no mark, so the step is undone; longer text means the step went the
/// other way, so it is undone and the other arrow is tried.
fn word_drop_paragraph_mark(line: &str, settings: &Settings, clip: &Clipboard) {
    let copy_now = || {
        let seq = clipboard::sequence();
        copy(seq, settings, clip)
    };
    let shorter: String = {
        let mut v: Vec<char> = line.chars().collect();
        v.pop();
        v.into_iter().collect()
    };
    for (step, back) in [(KEY_LEFT, KEY_RIGHT), (KEY_RIGHT, KEY_LEFT)] {
        input::send_combo(&[MOD_SHIFT], step);
        let got = copy_now();
        match got.as_deref() {
            Some(g) if g == line => {
                log::debug!("Word: paragraph mark dropped from the selection");
                return;
            }
            Some(g) if g == shorter => {
                input::send_combo(&[MOD_SHIFT], back);
                log::debug!("Word: no paragraph mark in the selection");
                return;
            }
            _ => {
                // Went the wrong way (or the copy failed): undo and try the other arrow.
                input::send_combo(&[MOD_SHIFT], back);
            }
        }
    }
    log::debug!("Word: could not tell whether the paragraph mark is selected");
}

/// Decision D37: in RichEdit controls, Home + Shift+End on a line that is not
/// the last selects the paragraph mark too, and pasting over it joins the line
/// with the next one. When the copied line ends with a line break, shrink the
/// selection by one character and check with another copy. Shift+Left moves
/// the wrong way in a right-to-left paragraph, so the other direction is tried
/// next. If neither gives the line without the break, keep the original
/// selection: the pasted result then carries the break itself.
fn drop_line_break(s: String, settings: &Settings, clip: &Clipboard) -> String {
    let trimmed = s.trim_end_matches(['\r', '\n']).to_string();
    if trimmed.len() == s.len() || trimmed.is_empty() {
        return s;
    }
    let try_copy = || {
        let seq = clipboard::sequence();
        copy(seq, settings, clip)
    };
    input::send_combo(&[MOD_SHIFT], KEY_LEFT);
    if try_copy().as_deref() == Some(trimmed.as_str()) {
        log::debug!("line break dropped from the selection (Shift+Left)");
        return trimmed;
    }
    input::send_combo(&[MOD_SHIFT], KEY_RIGHT);
    input::send_combo(&[MOD_SHIFT], KEY_RIGHT);
    if try_copy().as_deref() == Some(trimmed.as_str()) {
        log::debug!("line break dropped from the selection (Shift+Right)");
        return trimmed;
    }
    // Back to the original selection.
    input::send_combo(&[MOD_SHIFT], KEY_LEFT);
    log::debug!("line break kept in the selection");
    s
}

fn restore(clip: &Clipboard, backup: &Backup, seq_at_backup: u32) {
    // Nothing touched the clipboard: leave it alone.
    if clipboard::sequence() == seq_at_backup {
        return;
    }
    if let Err(e) = clip.restore(backup) {
        log::warn!("restore failed: {e}");
    }
}

/// Seconds since the previous press on the same window, when under 10 s: a
/// quick second press can mean the first one did not do what the user wanted.
fn repeat_seconds(hwnd: HWND) -> Option<f64> {
    static LAST: Mutex<Option<(usize, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().ok()?;
    let now = Instant::now();
    let prev = last.replace((hwnd.0 as usize, now));
    match prev {
        Some((h, t)) if h == hwnd.0 as usize && now.duration_since(t).as_secs_f64() < 10.0 => {
            Some(now.duration_since(t).as_secs_f64())
        }
        _ => None,
    }
}

fn describe(f: &FocusInfo) -> String {
    format!("{} class={} focus={}", f.image, f.fg_class, f.focus_class)
}

/// FR-6.1: the layout of the last letter of the result; with no letter, the
/// opposite of the active layout.
pub fn target_layout(
    result: &str,
    map: &LayoutMap,
    primary: u64,
    secondary: u64,
    active: u64,
) -> u64 {
    for c in result.chars().rev() {
        match map.letter_direction(c) {
            Some(Direction::PrimaryToSecondary) => return primary,
            Some(Direction::SecondaryToPrimary) => return secondary,
            None => {}
        }
    }
    if is_english(active) {
        secondary
    } else {
        primary
    }
}

fn convert_once(clip: &Clipboard, shared: &Arc<Mutex<Shared>>, settings: &Settings) -> Outcome {
    let mut t = Timings::new();
    crate::diag::begin();
    let outcome = convert_steps(clip, shared, settings, &mut t);
    let level = if matches!(
        outcome,
        Outcome::Converted | Outcome::NoText | Outcome::Unchanged
    ) {
        log::Level::Info
    } else {
        log::Level::Warn
    };
    log::log!(
        level,
        "press outcome={outcome:?} total_ms={} {}",
        t.total_ms(),
        t.line()
    );
    crate::diag::end(&format!("{outcome:?}"), t.total_ms(), &t.line());
    outcome
}

fn convert_steps(
    clip: &Clipboard,
    shared: &Arc<Mutex<Shared>>,
    settings: &Settings,
    t: &mut Timings,
) -> Outcome {
    // Step 2: FR-1.7.
    if !input::wait_modifiers_released(Duration::from_secs(1)) {
        log::warn!("modifiers still down after 1 s; released them");
    }
    t.mark("mods");

    // Step 3: context and the stop conditions.
    let Some(f) = focus::current() else {
        return Outcome::NoFocus;
    };
    log::debug!("target {}", describe(&f));
    crate::diag::set_str("app", &f.image);
    crate::diag::set_str("class", &f.fg_class);
    crate::diag::set_str("focus_class", &f.focus_class);
    crate::diag::set_str("profile", &format!("{:?}", f.profile));
    if let Some(s) = repeat_seconds(f.hwnd_focus) {
        crate::diag::set_num("repeat_s", format!("{s:.1}"));
    }
    if f.profile == Profile::Terminal {
        log::info!("terminal, nothing sent: {}", describe(&f));
        return Outcome::Terminal;
    }
    if f.is_elevated() && !focus::self_elevated() {
        if f.elevation == focus::Elevation::Unknown {
            log::warn!(
                "elevation of {} (pid {}) could not be read; treated as elevated",
                f.image,
                f.pid
            );
        } else {
            log::info!("elevated window, nothing sent: {}", describe(&f));
        }
        return Outcome::Elevated;
    }
    let active = layouts::thread_layout(f.thread_id);
    crate::diag::set_str("layout_before", &format!("{:08X}", active as u32));
    let (pair, map, installed_count) = {
        let s = shared.lock().unwrap();
        let Some(pair) = s.engine.pair else {
            return Outcome::NoPair;
        };
        let secondary = layout_pair::secondary_for_press(pair, active, &s.engine.installed);
        let Some(map) = s
            .engine
            .maps
            .get(&secondary)
            .or_else(|| s.engine.maps.get(&pair.secondary))
        else {
            return Outcome::NoPair;
        };
        let secondary = if s.engine.maps.contains_key(&secondary) {
            secondary
        } else {
            pair.secondary
        };
        (
            Pair {
                primary: pair.primary,
                secondary,
            },
            map.clone(),
            s.engine.installed.len(),
        )
    };
    t.mark("context");

    // Step 4: back up the clipboard.
    let backup = match clip.backup() {
        Ok(b) => b,
        Err(e) => {
            log::warn!("clipboard backup: {e}");
            return Outcome::ClipboardBusy;
        }
    };
    let seq_at_backup = clipboard::sequence();
    t.mark("backup");

    let mut focus_baseline = f.hwnd_focus;
    // Step 5: copy the selection.
    // Excel (SPEC 5.5 fallback, D43): in a right-to-left sheet Home does not reach
    // the start of the cell text in edit mode, so the line selection fails.
    // Commit the cell with Ctrl+Enter (it stays selected), copy the whole cell,
    // and paste the result into it.
    let mut text;
    let had_selection;
    if f.profile == Profile::Excel {
        input::send_combo(&[MOD_CTRL], input::KEY_RETURN);
        text = copy(seq_at_backup, settings, clip)
            .map(|s| s.trim_end_matches(['\r', '\n']).to_string());
        t.mark("copy_cell");
        if let Some(g) = focus::current() {
            focus_baseline = g.hwnd_focus;
        }
        had_selection = false;
        if text
            .as_deref()
            .is_some_and(|s| s.contains(['\t', '\n', '\r']))
        {
            log::info!("Excel: more than one cell selected; nothing converted");
            text = None;
        }
    } else {
        text = copy(seq_at_backup, settings, clip);
        t.mark("copy");
        had_selection = text.is_some();
    }

    // Step 6: no selection, select the line and copy again.
    if text.is_none() && f.profile != Profile::Excel {
        select_line(f.profile);
        let seq = clipboard::sequence();
        text = copy(seq, settings, clip);
        t.mark("copy_line");
        match f.profile {
            Profile::Default => text = text.map(|s| drop_line_break(s, settings, clip)),
            Profile::Word => {
                if let Some(s) = &text {
                    word_drop_paragraph_mark(s, settings, clip);
                }
            }
            _ => {}
        }
    }
    let Some(text) = text else {
        restore(clip, &backup, seq_at_backup);
        t.mark("restore");
        return Outcome::NoText;
    };

    // Steps 7, 8: convert.
    let result = convert(&text, &map);
    t.mark("convert");
    log::debug!("selection={had_selection} chars={}", text.chars().count());
    crate::diag::set_bool("selection", had_selection);
    crate::diag::set_num("chars", text.chars().count());
    log::trace!("copied {text:?} -> {result:?}");
    if result == text {
        restore(clip, &backup, seq_at_backup);
        t.mark("restore");
        return Outcome::Unchanged;
    }

    // Step 9: the result on the clipboard, out of history, rendered on request (D40).
    // CF_LOCALE for programs that read ANSI text (D46): the other language when
    // the result has any of its letters, English otherwise.
    let has_secondary = result.chars().any(|c| map.is_secondary_letter(c));
    let locale = (if has_secondary {
        pair.secondary
    } else {
        pair.primary
    } as u32)
        & 0xFFFF;
    if let Err(e) = clip.write_text_delayed(&result, locale) {
        log::warn!("write result: {e}");
        restore(clip, &backup, seq_at_backup);
        return Outcome::ClipboardBusy;
    }
    t.mark("write");

    // Step 10: still the same window?
    let still = focus::current()
        .map(|g| g.hwnd_focus == focus_baseline)
        .unwrap_or(false);
    if !still {
        restore(clip, &backup, seq_at_backup);
        return Outcome::FocusChanged;
    }

    // Step 11: paste, then wait until the target has read the text. With
    // delayed rendering Windows asks Bavel for the text at the moment the
    // target reads it, which is an exact signal (D27, D40). If something else
    // read it first (a clipboard monitor), fall back to waiting for the
    // clipboard to be closed.
    let sent = std::time::Instant::now();
    if !input::send_combo(&[MOD_CTRL], KEY_V) {
        log::warn!("Ctrl+V was not accepted by SendInput");
    }
    // Rendered before Ctrl+V: a clipboard monitor read it, not the target.
    let early_render = clipboard::rendered_at().map(|r| r < sent).unwrap_or(false);
    let max = Duration::from_millis(settings.paste_max_wait_ms.max(settings.paste_settle_ms));
    let settle = Duration::from_millis(settings.paste_settle_ms);
    if early_render {
        log::debug!("text rendered before Ctrl+V (a clipboard monitor read it); waiting by GetOpenClipboardWindow");
        clipboard::wait_paste_done(settle, max);
    } else {
        let read = bavel_win::poll_until(max, Duration::from_millis(2), || {
            clipboard::rendered_at().map(|r| r >= sent).unwrap_or(false)
        });
        if read {
            let after = clipboard::rendered_at()
                .map(|r| r.duration_since(sent).as_millis())
                .unwrap_or(0);
            log::debug!("target read the text {after} ms after Ctrl+V");
            // Let the target finish reading and close the clipboard.
            clipboard::wait_paste_done(settle, Duration::from_millis(500));
            // Office reads the clipboard more than once around a paste: the
            // first read can come from its own clipboard monitor (D45).
            if bavel_win::apps::slow_paste(&f.image) {
                bavel_win::sleep(Duration::from_millis(300));
            }
        } else {
            log::warn!(
                "target did not read the text within {} ms; restoring anyway",
                max.as_millis()
            );
        }
    }
    t.mark("paste");
    crate::diag::set_str("reader", &clipboard::last_reader());

    // Step 12: restore.
    if settings.restore_clipboard {
        if let Err(e) = clip.restore(&backup) {
            log::warn!("restore failed: {e}");
        }
        t.mark("restore");
    }

    // Step 13: switch layout (FR-6).
    if settings.switch_layout_after_convert {
        let target = target_layout(&result, &map, pair.primary, pair.secondary, active);
        let how = switch_layout::switch(
            f.hwnd_focus,
            f.hwnd_fg,
            f.thread_id,
            target,
            installed_count,
        );
        t.mark("switch");
        if how == SwitchMethod::Failed {
            log::warn!("layout switch to {target:08X} failed in {}", f.image);
        } else {
            log::debug!("layout switch {how:?} to {:08X}", target as u32);
        }
    }
    if settings.beep {
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
        }
    }
    Outcome::Converted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_is_layout_of_last_letter() {
        let m = bavel_core::reference::us_hebrew();
        let (p, s) = (0x0409_0409u64, 0xF03D_040Du64);
        assert_eq!(target_layout("שלום", &m, p, s, p), s);
        assert_eq!(target_layout("akuo 1.", &m, p, s, s), p);
        assert_eq!(target_layout("hello שלום", &m, p, s, p), s);
        assert_eq!(
            target_layout("123", &m, p, s, p),
            s,
            "no letter: opposite of active"
        );
        assert_eq!(target_layout("123", &m, p, s, s), p);
    }
}
