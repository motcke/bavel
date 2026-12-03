//! Scenarios and the report.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use bavel_core::{convert, LayoutMap};
use bavel_win::clipboard::{Backup, Clipboard, CF_UNICODETEXT};
use bavel_win::input::{key_event, send_vk_combo, type_text};
use bavel_win::layout_pair::{primary_lang, LANG_HEBREW};
use bavel_win::{focus, layouts, switch_layout};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_COMMAND, WM_HOTKEY};

use crate::win::{self, sleep_ms, wait, EditWindow};

const VK_F10: u16 = 0x79;
const VK_F11: u16 = 0x7A;
const VK_CTRL: u16 = 0x11;
const VK_SHIFT: u16 = 0x10;
const VK_LSHIFT: u16 = 0xA0;
const VK_A: u16 = 0x41;
const VK_C: u16 = 0x43;
const VK_V: u16 = 0x56;
const VK_DELETE: u16 = 0x2E;
const VK_HOME: u16 = 0x24;
const VK_END: u16 = 0x23;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_RETURN: u16 = 0x0D;
const VK_F2: u16 = 0x71;
const VK_PAUSE: u16 = 0x13;

const CMD_TOGGLE: usize = 100;
const CMD_HOTKEY: usize = 101;
const CMD_AUTOSTART: usize = 102;
const CMD_RELOAD: usize = 104;
const CMD_EXIT: usize = 106;

struct Row {
    group: String,
    name: String,
    ok: Option<bool>, // None = info / skipped
    detail: String,
}

pub struct Ctx {
    exe: PathBuf,
    root: PathBuf,
    home: PathBuf,
    bavel: Option<Child>,
    log_pos: usize,
    clip: Clipboard,
    map: LayoutMap,
    us: u64,
    he: u64,
    rows: Vec<Row>,
    filter: Vec<String>,
    edit: EditWindow,
    rich: EditWindow,
    hotkey_vk: u16,
    timings: Vec<(String, u128)>,
    counter: u32,
}

type R = Result<String, String>;

fn norm(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_end_matches('\n')
        .to_string()
}

fn ensure(cond: bool, what: impl Into<String>) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(what.into())
    }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::new();
    let bytes: Vec<u32> = s.bytes().filter_map(val).collect();
    for c in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, v) in c.iter().enumerate() {
            n |= v << (18 - 6 * i);
        }
        for i in 0..c.len().saturating_sub(1) {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    out
}

impl Ctx {
    fn selected(&self, group: &str, name: &str) -> bool {
        self.filter.is_empty()
            || self
                .filter
                .iter()
                .any(|f| group.contains(f.as_str()) || name.contains(f.as_str()))
    }

    fn record(&mut self, group: &str, name: &str, r: R) {
        let (ok, detail) = match r {
            Ok(d) => (Some(true), d),
            Err(d) => (Some(false), d),
        };
        println!(
            "[{}] {group} / {name}: {detail}",
            if ok == Some(true) { "PASS" } else { "FAIL" }
        );
        self.rows.push(Row {
            group: group.into(),
            name: name.into(),
            ok,
            detail,
        });
    }

    fn info(&mut self, group: &str, name: &str, detail: String) {
        println!("[INFO] {group} / {name}: {detail}");
        self.rows.push(Row {
            group: group.into(),
            name: name.into(),
            ok: None,
            detail,
        });
    }

    fn run(&mut self, group: &str, name: &str, f: impl FnOnce(&mut Ctx) -> R) {
        if !self.selected(group, name) {
            return;
        }
        let r = f(self);
        self.record(group, name, r);
    }

    // ------------------------------------------------------------ Bavel process

    fn log_path(&self) -> PathBuf {
        self.home.join("bavel.log")
    }

    fn log_text(&self) -> String {
        std::fs::read(self.log_path())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    fn mark(&mut self) {
        self.log_pos = self.log_text().len();
    }

    fn new_log(&self) -> String {
        let t = self.log_text();
        t.get(self.log_pos.min(t.len())..).unwrap_or("").to_string()
    }

    fn wait_log(&self, needle: &str, timeout_ms: u64) -> Option<String> {
        wait(timeout_ms, || {
            self.new_log()
                .lines()
                .find(|l| l.contains(needle))
                .map(|s| s.to_string())
        })
    }

    /// Wait for the next "press outcome=" line: (outcome, total_ms).
    fn wait_outcome(&self, timeout_ms: u64) -> Option<(String, u128)> {
        let line = self.wait_log("press outcome=", timeout_ms)?;
        let outcome = line
            .split("outcome=")
            .nth(1)?
            .split_whitespace()
            .next()?
            .to_string();
        let ms = line
            .split("total_ms=")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        Some((outcome, ms))
    }

    fn write_config(&self, hotkey: &str, extra: &str) {
        let _ = std::fs::create_dir_all(&self.home);
        let text = format!("hotkey = \"{hotkey}\"\nlog_level = \"trace\"\n{extra}");
        std::fs::write(self.home.join("config.toml"), text).unwrap();
    }

    fn start_bavel(&mut self, args: &[&str]) -> Result<(), String> {
        self.mark();
        let child = Command::new(&self.exe)
            .args(args)
            .env("BAVEL_HOME", &self.home)
            .spawn()
            .map_err(|e| format!("start bavel: {e}"))?;
        crate::guard::set_bavel_pid(child.id());
        self.bavel = Some(child);
        self.wait_log("registered", 5000)
            .ok_or("Bavel did not log a hotkey registration")?;
        sleep_ms(200);
        Ok(())
    }

    fn main_window(&self) -> Option<HWND> {
        win::find_window("Bavel.Main")
    }

    fn command(&self, cmd: usize) -> bool {
        self.main_window()
            .map(|h| win::post(h, WM_COMMAND, cmd, 0))
            .unwrap_or(false)
    }

    fn stop_bavel(&mut self) {
        if let Some(mut c) = self.bavel.take() {
            self.command(CMD_EXIT);
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if let Ok(Some(_)) = c.try_wait() {
                    return;
                }
                sleep_ms(50);
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn reload(&mut self) {
        self.mark();
        self.command(CMD_RELOAD);
        let _ = self.wait_log("settings reloaded", 3000);
        sleep_ms(100);
    }

    // ------------------------------------------------------------ clipboard and keys

    fn set_clip_text(&self, s: &str) {
        let mut units: Vec<u16> = s.encode_utf16().collect();
        units.push(0);
        let bytes = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let _ = self.clip.restore(&Backup {
            formats: vec![(CF_UNICODETEXT, bytes)],
        });
    }

    fn clip_text(&self) -> Option<String> {
        self.clip.read_text().ok().flatten()
    }

    fn sentinel(&mut self) -> String {
        self.counter += 1;
        let s = format!("bavel-sim sentinel {}", self.counter);
        self.set_clip_text(&s);
        s
    }

    fn press_hotkey(&self) {
        crate::guard::check();
        send_vk_combo(&[], self.hotkey_vk);
    }

    fn keys(&self, mods: &[u16], key: u16, times: usize) {
        for _ in 0..times {
            crate::guard::check();
            send_vk_combo(mods, key);
        }
    }

    /// Ctrl+A, Ctrl+C, read the clipboard.
    fn copy_all(&self) -> Option<String> {
        let seq = bavel_win::clipboard::sequence();
        self.keys(&[VK_CTRL], VK_A, 1);
        sleep_ms(80);
        send_vk_combo(&[VK_CTRL], VK_C);
        wait(1500, || {
            (bavel_win::clipboard::sequence() != seq).then_some(())
        })?;
        sleep_ms(30);
        self.clip_text()
    }

    /// Put the focused window in a layout.
    fn set_layout(&self, hkl: u64) -> bool {
        let Some(f) = focus::current() else {
            return false;
        };
        let m = switch_layout::switch(f.hwnd_focus, f.hwnd_fg, f.thread_id, hkl, 2);
        m != switch_layout::SwitchMethod::Failed
    }

    fn focused_layout(&self) -> u64 {
        focus::current()
            .map(|f| layouts::thread_layout(f.thread_id))
            .unwrap_or(0)
    }

    fn layout_name(&self, h: u64) -> &'static str {
        if h as u32 == self.us as u32 {
            "EN"
        } else if h as u32 == self.he as u32 {
            "HE"
        } else {
            "?"
        }
    }

    /// Expected layout after a conversion: the layout of the last letter (FR-6.1).
    fn expected_layout(&self, result: &str, before: u64) -> u64 {
        for c in result.chars().rev() {
            if self.map.is_primary_letter(c) {
                return self.us;
            }
            if self.map.is_secondary_letter(c) {
                return self.he;
            }
        }
        if primary_lang(before) == LANG_HEBREW {
            self.us
        } else {
            self.he
        }
    }

    /// The common check after a press: outcome, clipboard restored, text, layout.
    #[allow(clippy::too_many_arguments)]
    fn check_press(
        &mut self,
        label: &str,
        sentinel: &str,
        expect_outcome: &str,
        got_text: impl FnOnce(&Ctx) -> Option<String>,
        expect_text: &str,
        expect_layout: Option<u64>,
        started: Instant,
    ) -> R {
        let (outcome, ms) = self
            .wait_outcome(6000)
            .ok_or("no outcome line in the log within 6 s")?;
        let wall = started.elapsed().as_millis();
        ensure(
            outcome == expect_outcome,
            format!("outcome {outcome}, expected {expect_outcome}"),
        )?;
        sleep_ms(60);
        let clip = self.clip_text().unwrap_or_default();
        ensure(
            clip == sentinel,
            format!("clipboard not restored: {clip:?}"),
        )?;
        let layout_now = self.focused_layout();
        let text = got_text(self).ok_or("could not read the text back")?;
        ensure(
            norm(&text) == norm(expect_text),
            format!("text {:?}, expected {:?}", norm(&text), norm(expect_text)),
        )?;
        if let Some(l) = expect_layout {
            ensure(
                layout_now as u32 == l as u32,
                format!(
                    "layout {} after converting, expected {}",
                    self.layout_name(layout_now),
                    self.layout_name(l)
                ),
            )?;
        }
        self.timings.push((label.to_string(), ms));
        Ok(format!(
            "{outcome}; Bavel {ms} ms, hotkey to log {wall} ms; layout {}",
            self.layout_name(layout_now)
        ))
    }
}

// ------------------------------------------------------------ own edit windows

enum Sel {
    /// Select UTF-16 units `start..end`.
    Range(usize, usize),
    /// Caret at this UTF-16 position, nothing selected.
    Caret(usize),
}

fn expected_line_conversion(map: &LayoutMap, text: &str, caret: usize) -> String {
    // The visual line holding the caret is converted (FR-4.1). Our test lines do not wrap.
    let units: Vec<u16> = text.encode_utf16().collect();
    let before = String::from_utf16_lossy(&units[..caret]);
    let start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = text[start..]
        .find('\n')
        .map(|i| start + i)
        .unwrap_or(text.len());
    format!(
        "{}{}{}",
        &text[..start],
        convert(&text[start..end], map),
        &text[end..]
    )
}

fn edit_case(ctx: &mut Ctx, rich: bool, text: &str, sel: Sel, start_layout: u64) -> R {
    let w = if rich { ctx.rich } else { ctx.edit };
    ensure(
        win::force_foreground(w.top),
        "could not focus the test window",
    )?;
    w.set_text(text);
    let text_crlf = w.text(); // what the control holds (CRLF in EDIT, CR in RichEdit)
    let (expect, label, converted_part) = match sel {
        Sel::Range(a, b) => {
            w.select(a, b);
            let units: Vec<u16> = text_crlf.encode_utf16().collect();
            let pre = String::from_utf16_lossy(&units[..a]);
            let mid = String::from_utf16_lossy(&units[a..b]);
            let post = String::from_utf16_lossy(&units[b..]);
            (
                format!("{pre}{}{post}", convert(&mid, &ctx.map)),
                "selection",
                convert(&mid, &ctx.map),
            )
        }
        Sel::Caret(p) => {
            w.select(p, p);
            // Positions count CRLF as two units in EDIT; work on text with plain \n.
            let units: Vec<u16> = text_crlf.encode_utf16().collect();
            let prefix = String::from_utf16_lossy(&units[..p.min(units.len())]);
            let p_norm = p.min(units.len()) - prefix.matches("\r\n").count();
            let plain = text_crlf.replace("\r\n", "\n").replace('\r', "\n");
            let full = expected_line_conversion(&ctx.map, &plain, p_norm);
            let line_start = plain[..].encode_utf16().take(p_norm).collect::<Vec<_>>();
            let before = String::from_utf16_lossy(&line_start);
            let ls = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
            let le = plain[ls..]
                .find('\n')
                .map(|i| ls + i)
                .unwrap_or(plain.len());
            let part = convert(&plain[ls..le], &ctx.map);
            (full, "line", part)
        }
    };
    ensure(
        ctx.set_layout(start_layout),
        "could not set the starting layout",
    )?;
    let sentinel = ctx.sentinel();
    ctx.mark();
    let t = Instant::now();
    ctx.press_hotkey();
    let target_layout = ctx.expected_layout(&converted_part, start_layout);
    let changed_text = expect.clone();
    let r = ctx.check_press(
        &format!("{} {label}", if rich { "RichEdit" } else { "Edit" }),
        &sentinel,
        "Converted",
        move |_| Some(w.text()),
        &changed_text,
        Some(target_layout),
        t,
    );
    r.map(|d| format!("{:?} -> {:?}; {d}", norm(text), norm(&expect)))
}

// ------------------------------------------------------------ keyboard-driven targets

/// A target driven only by keys (Notepad, Chrome): type text, place the caret, read with Ctrl+A/C.
#[allow(clippy::too_many_arguments)]
fn keyboard_case(
    ctx: &mut Ctx,
    top: HWND,
    label: &str,
    text: &str,
    place: &dyn Fn(&Ctx),
    expect: &str,
    start_layout: u64,
    expect_outcome: &str,
) -> R {
    ensure(
        win::force_foreground(top),
        format!("could not focus {label}"),
    )?;
    sleep_ms(150);
    ctx.keys(&[VK_CTRL], VK_A, 1);
    ctx.keys(&[], VK_DELETE, 1);
    // Paste the starting text: synthetic Unicode typing proved unreliable in
    // the Windows 11 Notepad.
    ctx.set_clip_text(text);
    sleep_ms(50);
    ctx.keys(&[VK_CTRL], VK_V, 1);
    sleep_ms(150);
    place(ctx);
    sleep_ms(100);
    ensure(
        ctx.set_layout(start_layout),
        "could not set the starting layout",
    )?;
    let sentinel = ctx.sentinel();
    ctx.mark();
    let t = Instant::now();
    ctx.press_hotkey();
    let layout = if expect_outcome == "Converted" {
        Some(ctx.expected_layout(&changed_part(text, expect), start_layout))
    } else {
        None
    };
    let r = ctx.check_press(
        label,
        &sentinel,
        expect_outcome,
        |c| c.copy_all(),
        expect,
        layout,
        t,
    );
    // Leave the field clean.
    ctx.keys(&[], VK_END, 1);
    r.map(|d| format!("{:?} -> {:?}; {d}", norm(text), norm(expect)))
}

/// The part of `after` that differs from `before`: the converted text, whose last
/// letter decides the layout (FR-6.1).
fn changed_part(before: &str, after: &str) -> String {
    let a: Vec<char> = before.chars().collect();
    let b: Vec<char> = after.chars().collect();
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    b[pre..b.len() - suf].iter().collect()
}

fn select_chars(start: usize, len: usize) -> impl Fn(&Ctx) {
    move |c: &Ctx| {
        c.keys(&[], VK_HOME, 1);
        c.keys(&[], VK_RIGHT, start);
        c.keys(&[VK_SHIFT], VK_RIGHT, len);
    }
}

fn caret_on_line(line: usize) -> impl Fn(&Ctx) {
    move |c: &Ctx| {
        c.keys(&[VK_CTRL], VK_HOME, 1);
        c.keys(&[], VK_DOWN, line);
        c.keys(&[], VK_RIGHT, 2);
    }
}

// ------------------------------------------------------------ Office helper

struct Office {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    hwnd: HWND,
}

impl Office {
    fn start(root: &Path, app: &str) -> Result<Office, String> {
        let script = root.join("crates/bavel-sim/assets/office.ps1");
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg(app)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("powershell: {e}"))?;
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        let hwnd = line
            .trim()
            .strip_prefix("hwnd ")
            .and_then(|s| s.parse::<isize>().ok())
            .ok_or(format!("{app} did not start: {}", line.trim()))?;
        Ok(Office {
            child,
            stdin,
            stdout,
            hwnd: HWND(hwnd as *mut _),
        })
    }

    fn call(&mut self, cmd: &str) -> Result<String, String> {
        writeln!(self.stdin, "{cmd}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let line = line.trim().to_string();
        if let Some(e) = line.strip_prefix("error ") {
            return Err(e.to_string());
        }
        Ok(line)
    }

    fn set(&mut self, text: &str) -> Result<(), String> {
        self.call(&format!("set {}", b64(text.as_bytes())))
            .map(|_| ())
    }

    fn get(&mut self) -> Result<String, String> {
        let l = self.call("get")?;
        let b = l.strip_prefix("text ").ok_or(format!("bad reply {l}"))?;
        Ok(String::from_utf8_lossy(&unb64(b)).into_owned())
    }

    fn quit(mut self) {
        let _ = self.call("quit");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            sleep_ms(100);
        }
        let _ = self.child.kill();
    }
}

// ------------------------------------------------------------ scenarios

fn scenarios_edit(ctx: &mut Ctx) {
    let (us, he) = (ctx.us, ctx.he);
    for rich in [false, true] {
        let g = if rich {
            "RichEdit window"
        } else {
            "Edit window"
        };
        ctx.run(g, "selection only", |c| {
            edit_case(c, rich, "hello akuo world", Sel::Range(6, 10), us)
        });
        ctx.run(g, "line without selection", |c| {
            edit_case(c, rich, "akuo nv bannk?", Sel::Caret(5), us)
        });
        ctx.run(g, "hebrew line to english", |c| {
            edit_case(c, rich, "שלום, מה שלומך?", Sel::Caret(3), he)
        });
        ctx.run(g, "middle line of three", |c| {
            edit_case(
                c,
                rich,
                "first line\nakuo nv bannk\nlast line",
                Sel::Caret(14),
                us,
            )
        });
        ctx.run(g, "mixed text both directions", |c| {
            edit_case(c, rich, "hello שלום", Sel::Caret(2), us)
        });
        ctx.run(g, "caps lock text", |c| {
            edit_case(c, rich, "AKUO", Sel::Caret(4), us)
        });
        ctx.run(g, "acronym kept", |c| {
            edit_case(c, rich, "שלום USA.", Sel::Caret(1), he)
        });
    }
    ctx.run("Edit window", "second press converts back", |c| {
        let w = c.edit;
        edit_case(c, false, "akuo nv bannk?", Sel::Caret(3), us)?;
        let after_first = w.text();
        let s = c.sentinel();
        c.mark();
        let t = Instant::now();
        c.press_hotkey();
        c.check_press(
            "Edit second press",
            &s,
            "Converted",
            move |_| Some(w.text()),
            "akuo nv bannk?",
            Some(us),
            t,
        )
        .map(|d| format!("{:?} -> back; {d}", norm(&after_first)))
    });
    ctx.run("Edit window", "nothing to convert (digits)", |c| {
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        w.set_text("12345");
        w.select(2, 2);
        let s = c.sentinel();
        c.mark();
        c.press_hotkey();
        let (o, _) = c.wait_outcome(5000).ok_or("no outcome")?;
        ensure(o == "Unchanged", format!("outcome {o}"))?;
        ensure(
            c.clip_text().as_deref() == Some(s.as_str()),
            "clipboard not restored",
        )?;
        ensure(w.text() == "12345", "text changed")?;
        Ok("Unchanged, no paste, clipboard restored".into())
    });
    ctx.run("Edit window", "empty line", |c| {
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        w.set_text("");
        let s = c.sentinel();
        c.mark();
        c.press_hotkey();
        let (o, _) = c.wait_outcome(5000).ok_or("no outcome")?;
        ensure(o == "NoText", format!("outcome {o}"))?;
        ensure(
            c.clip_text().as_deref() == Some(s.as_str()),
            "clipboard not restored",
        )?;
        Ok("NoText, clipboard restored".into())
    });
}

fn dib_bytes() -> Vec<u8> {
    // 4x4 32-bit BITMAPINFOHEADER image.
    let mut v = Vec::new();
    for x in [40u32, 4, 4] {
        v.extend(x.to_le_bytes());
    }
    v.extend(1u16.to_le_bytes());
    v.extend(32u16.to_le_bytes());
    for x in [0u32, 64, 2835, 2835, 0, 0] {
        v.extend(x.to_le_bytes());
    }
    for i in 0..16u32 {
        v.extend((0xFF00_0000 | (i * 0x00101010)).to_le_bytes());
    }
    v
}

fn hdrop_bytes(paths: &[&str]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(20u32.to_le_bytes()); // pFiles
    v.extend(0i32.to_le_bytes());
    v.extend(0i32.to_le_bytes());
    v.extend(0u32.to_le_bytes()); // fNC
    v.extend(1u32.to_le_bytes()); // fWide
    for p in paths {
        for u in p.encode_utf16().chain(std::iter::once(0)) {
            v.extend(u.to_le_bytes());
        }
    }
    v.extend(0u16.to_le_bytes());
    v
}

fn clipboard_case(ctx: &mut Ctx, formats: Vec<(u32, Vec<u8>)>) -> R {
    let w = ctx.edit;
    ensure(win::force_foreground(w.top), "focus")?;
    w.set_text("akuo nv bannk?");
    w.select(3, 3);
    let _ = ctx.set_layout(ctx.us);
    ctx.clip
        .restore(&Backup { formats })
        .map_err(|e| e.to_string())?;
    sleep_ms(50);
    let before = ctx.clip.backup().map_err(|e| e.to_string())?;
    ctx.mark();
    ctx.press_hotkey();
    let (o, _) = ctx.wait_outcome(5000).ok_or("no outcome")?;
    ensure(o == "Converted", format!("outcome {o}"))?;
    sleep_ms(60);
    let after = ctx.clip.backup().map_err(|e| e.to_string())?;
    ensure(
        norm(&w.text()) == "שלום מה נשממל?",
        format!("text {:?}", w.text()),
    )?;
    let fmts = |b: &Backup| b.formats.iter().map(|f| f.0).collect::<Vec<_>>();
    if before != after {
        let missing: Vec<u32> = before
            .formats
            .iter()
            .filter(|f| !after.formats.contains(f))
            .map(|f| f.0)
            .collect();
        return Err(format!(
            "clipboard differs: before {:?}, after {:?}, missing or changed {:?}",
            fmts(&before),
            fmts(&after),
            missing
        ));
    }
    Ok(format!(
        "identical after the press, formats {:?}",
        fmts(&after)
    ))
}

fn scenarios_clipboard(ctx: &mut Ctx) {
    ctx.run("Clipboard", "text restored", |c| {
        let mut u: Vec<u16> = "original text".encode_utf16().collect();
        u.push(0);
        clipboard_case(
            c,
            vec![(
                CF_UNICODETEXT,
                u.iter().flat_map(|x| x.to_le_bytes()).collect(),
            )],
        )
    });
    ctx.run("Clipboard", "image restored", |c| {
        clipboard_case(c, vec![(8 /* CF_DIB */, dib_bytes())])
    });
    ctx.run("Clipboard", "file list restored", |c| {
        clipboard_case(
            c,
            vec![(
                15, /* CF_HDROP */
                hdrop_bytes(&["C:\\Windows\\win.ini", "C:\\Windows\\system.ini"]),
            )],
        )
    });
    ctx.run("Clipboard", "empty clipboard stays empty", |c| {
        clipboard_case(c, vec![])
    });
    ctx.run("Clipboard", "history exclusion formats are set", |c| {
        // Read what Bavel put on the clipboard just before pasting, by watching
        // with restore_clipboard off.
        c.write_config("F10", "restore_clipboard = false\n");
        c.reload();
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        w.set_text("akuo");
        w.select(2, 2);
        c.sentinel();
        c.mark();
        c.press_hotkey();
        let (o, _) = c.wait_outcome(5000).ok_or("no outcome")?;
        sleep_ms(60);
        let b = c.clip.backup().map_err(|e| e.to_string())?;
        c.write_config("F10", "");
        c.reload();
        ensure(o == "Converted", format!("outcome {o}"))?;
        let names: Vec<String> = b.formats.iter().map(|f| format_name(f.0)).collect();
        for need in [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ] {
            ensure(
                names.iter().any(|n| n == need),
                format!("{need} missing: {names:?}"),
            )?;
        }
        Ok(format!(
            "formats on the temporary clipboard: {}",
            names.join(", ")
        ))
    });
}

fn format_name(f: u32) -> String {
    use windows::Win32::System::DataExchange::GetClipboardFormatNameW;
    let mut buf = [0u16; 128];
    let n = unsafe { GetClipboardFormatNameW(f, &mut buf) };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        format!("{f}")
    }
}

fn scenarios_app_shell(ctx: &mut Ctx) {
    ctx.run("Hotkey", "press while busy is ignored", |c| {
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        w.set_text("akuo");
        w.select(2, 2);
        let _ = c.set_layout(c.us);
        let s = c.sentinel();
        c.mark();
        // Two presses in one burst: the second arrives during the first conversion.
        c.press_hotkey();
        c.press_hotkey();
        let (o, _) = c.wait_outcome(5000).ok_or("no outcome")?;
        sleep_ms(400);
        let log = c.new_log();
        let outcomes = log.matches("press outcome=").count();
        ensure(o == "Converted", format!("outcome {o}"))?;
        ensure(norm(&w.text()) == "שלום", format!("text {:?}", w.text()))?;
        ensure(
            c.clip_text().as_deref() == Some(s.as_str()),
            "clipboard not restored",
        )?;
        let busy = log.contains("press ignored: busy");
        ensure(
            busy && outcomes == 1,
            format!("busy line {busy}, {outcomes} outcomes"),
        )?;
        Ok("second press logged as busy, one conversion".into())
    });
    ctx.run("Hotkey", "waits for a held Shift (FR-1.7)", |c| {
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        w.set_text("akuo");
        w.select(2, 2);
        let _ = c.set_layout(c.us);
        let s = c.sentinel();
        c.mark();
        let main = c.main_window().ok_or("no Bavel window")?;
        key_event(VK_LSHIFT, false);
        win::post(main, WM_HOTKEY, 1, 0);
        sleep_ms(300);
        key_event(VK_LSHIFT, true);
        let t = Instant::now();
        let r = c.check_press(
            "Edit with Shift held",
            &s,
            "Converted",
            move |_| Some(w.text()),
            "שלום",
            Some(c.he),
            t,
        );
        r.map(|d| format!("Shift held 300 ms, then released; {d}"))
    });
    ctx.run("Tray", "disable and enable", |c| {
        let w = c.edit;
        ensure(win::force_foreground(w.top), "focus")?;
        c.command(CMD_TOGGLE);
        sleep_ms(200);
        w.set_text("akuo");
        w.select(2, 2);
        c.mark();
        c.press_hotkey();
        let none = c.wait_outcome(1500).is_none();
        let unchanged = w.text() == "akuo";
        c.command(CMD_TOGGLE);
        sleep_ms(200);
        ensure(none && unchanged, "converted while disabled")?;
        let enabled_again = std::fs::read_to_string(c.home.join("config.toml"))
            .unwrap_or_default()
            .contains("enabled = true");
        ensure(enabled_again, "config not saved as enabled")?;
        Ok("no conversion while disabled; setting saved".into())
    });
    ctx.run("Tray", "start with Windows toggles the Run value", |c| {
        let before = run_value();
        if before.is_some() {
            return Err(format!(
                "a Run value named Bavel already exists ({before:?}); not touching it"
            ));
        }
        c.command(CMD_AUTOSTART);
        let on = wait(2000, run_value);
        c.command(CMD_AUTOSTART);
        let off = wait(2000, || run_value().is_none().then_some(())).is_some();
        let on = on.ok_or("Run value was not created")?;
        ensure(
            on.contains("bavel.exe") && on.starts_with('"'),
            format!("value {on}"),
        )?;
        ensure(off, "Run value was not removed")?;
        Ok(format!("created {on}, then removed"))
    });
    ctx.run("Tray", "second instance shows a message and exits", |c| {
        let mut child = Command::new(&c.exe)
            .env("BAVEL_HOME", &c.home)
            .spawn()
            .map_err(|e| e.to_string())?;
        let pid = child.id();
        let dlg = wait(4000, || {
            win::top_windows()
                .into_iter()
                .find(|w| w.3 == pid && w.1 == "#32770")
        });
        let Some(dlg) = dlg else {
            let _ = child.kill();
            return Err("no message box from the second instance".into());
        };
        win::post(dlg.0, WM_CLOSE, 0, 0);
        let code =
            wait(3000, || child.try_wait().ok().flatten()).ok_or("second instance did not exit")?;
        ensure(
            code.code() == Some(1),
            format!("exit code {:?}", code.code()),
        )?;
        ensure(c.main_window().is_some(), "first instance gone")?;
        Ok("message box shown, exit code 1, first instance still running".into())
    });
}

fn run_value() -> Option<String> {
    let out = Command::new("reg")
        .args([
            "query",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "/v",
            "Bavel",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.lines()
        .find(|l| l.contains("REG_SZ"))
        .map(|l| l.split("REG_SZ").nth(1).unwrap_or("").trim().to_string())
}

fn dialog_window() -> Option<HWND> {
    win::find_window("Bavel.HotkeyDialog")
}

fn scenarios_hotkeys(ctx: &mut Ctx) {
    ctx.run(
        "Hotkey dialog",
        "change to Pause, works now and after restart",
        |c| {
            c.command(CMD_HOTKEY);
            let dlg = wait(3000, dialog_window).ok_or("dialog did not open")?;
            ensure(win::force_foreground(dlg), "focus dialog")?;
            sleep_ms(150);
            send_vk_combo(&[], VK_PAUSE);
            sleep_ms(200);
            c.mark();
            win::post(dlg, WM_COMMAND, 1, 0); // Save
            wait(3000, || dialog_window().is_none().then_some(())).ok_or("dialog stayed open")?;
            let cfg = std::fs::read_to_string(c.home.join("config.toml")).unwrap_or_default();
            ensure(
                cfg.contains("hotkey = \"Pause\""),
                "config does not say Pause",
            )?;
            c.hotkey_vk = VK_PAUSE;
            let us = c.us;
            let now = edit_case(c, false, "akuo", Sel::Caret(2), us)?;
            c.stop_bavel();
            c.start_bavel(&[])?;
            let restarted = edit_case(c, false, "guko", Sel::Caret(2), us);
            c.hotkey_vk = VK_F10;
            c.write_config("F10", "");
            c.reload();
            let restarted = restarted?;
            Ok(format!(
                "dialog saved Pause. Now: {now}. After restart: {restarted}"
            ))
        },
    );
    ctx.run(
        "Hotkey dialog",
        "taken key: message, dialog, no crash",
        |c| {
            let ok = unsafe {
                RegisterHotKey(None, 77, HOT_KEY_MODIFIERS(MOD_NOREPEAT.0), VK_F11 as u32).is_ok()
            };
            ensure(ok, "the harness could not take F11 itself")?;
            c.write_config("F11", "");
            c.mark();
            c.command(CMD_RELOAD);
            let failed = c.wait_log("could not be registered", 3000).is_some();
            let dlg = wait(3000, dialog_window);
            if let Some(d) = dlg {
                win::post(d, WM_CLOSE, 0, 0);
                sleep_ms(300);
            }
            unsafe {
                let _ = UnregisterHotKey(None, 77);
            }
            let alive = c
                .bavel
                .as_mut()
                .map(|b| b.try_wait().ok().flatten().is_none())
                .unwrap_or(false);
            c.write_config("F10", "");
            c.reload();
            ensure(failed, "no registration failure in the log")?;
            ensure(dlg.is_some(), "the hotkey dialog did not open")?;
            ensure(alive, "Bavel exited")?;
            let back = c.new_log().contains("hotkey F10 registered");
            ensure(back, "F10 not registered again after the fix")?;
            Ok("failure logged, dialog opened, Bavel kept running, F10 back after reload".into())
        },
    );
    // FR-1.4 (Caps Lock, Print Screen) was checked on 2026-12-02 and both keys
    // were dropped from the allowed list (D41); see docs/acceptance/v1.md.
}

fn scenarios_guarded(ctx: &mut Ctx) {
    ctx.run("Not touched", "elevated Notepad (FR-8.2)", |c| {
        let mut elevated = None;
        for w in win::top_windows() {
            if w.1 == "Notepad" && focus::process_elevation(w.3) != focus::Elevation::No {
                elevated = Some(w);
                break;
            }
        }
        let w = elevated.ok_or("no elevated Notepad window is open")?;
        ensure(
            win::force_foreground(w.0),
            "could not focus the elevated Notepad",
        )?;
        sleep_ms(200);
        let s = c.sentinel();
        c.mark();
        c.press_hotkey();
        let mut how = "hotkey";
        let mut out = c.wait_outcome(1500);
        if out.is_none() {
            // UIPI drops synthetic keys aimed at an elevated foreground window; post the hotkey instead.
            how = "posted WM_HOTKEY (synthetic F10 is blocked by UIPI)";
            win::post(c.main_window().ok_or("no Bavel window")?, WM_HOTKEY, 1, 0);
            out = c.wait_outcome(3000);
        }
        let (o, _) = out.ok_or("no outcome")?;
        ensure(o == "Elevated", format!("outcome {o}"))?;
        ensure(
            c.clip_text().as_deref() == Some(s.as_str()),
            "clipboard changed",
        )?;
        Ok(format!(
            "{how}; outcome Elevated; clipboard untouched (elevation {:?})",
            focus::process_elevation(w.3)
        ))
    });
    ctx.run("Not touched", "terminal (FR-8.1)", |c| {
        // `start` opens a new console with its own handles (the harness's
        // output may be redirected, and a child would inherit that).
        // The title must be quoted, or `start` takes it for the program to run.
        let _ = std::os::windows::process::CommandExt::raw_arg(
            &mut Command::new("cmd.exe"),
            r#"/c start "BavelSimTerminal" cmd.exe /k title BavelSimTerminal"#,
        )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let term = wait(8000, || {
            win::top_windows()
                .into_iter()
                .find(|w| w.2.contains("BavelSimTerminal") && w.1 != "#32770")
        });
        let r = (|| {
            let term = term.clone().ok_or("terminal window not found")?;
            ensure(
                win::force_foreground(term.0),
                "could not focus the terminal",
            )?;
            sleep_ms(300);
            let s = c.sentinel();
            c.mark();
            c.press_hotkey();
            let (o, _) = c.wait_outcome(4000).ok_or("no outcome")?;
            ensure(o == "Terminal", format!("outcome {o}"))?;
            ensure(
                c.clip_text().as_deref() == Some(s.as_str()),
                "clipboard changed",
            )?;
            let alive = win::top_windows().iter().any(|w| w.0 == term.0);
            ensure(alive, "the terminal window closed")?;
            Ok(format!(
                "{} ({}): outcome Terminal, nothing sent, clipboard untouched, the terminal is still open",
                term.1, term.2
            ))
        })();
        if let Some(t) = term {
            win::post(t.0, WM_CLOSE, 0, 0);
            sleep_ms(500);
        }
        r
    });
}

fn scenarios_notepad(ctx: &mut Ctx) {
    if !ctx.selected("Notepad", "") && !ctx.filter.iter().any(|f| "Notepad".contains(f.as_str())) {
        return;
    }
    let before: Vec<isize> = win::top_windows()
        .iter()
        .filter(|w| w.1 == "Notepad")
        .map(|w| w.0 .0 as isize)
        .collect();
    let _ = Command::new("notepad.exe").spawn();
    let np = wait(8000, || {
        win::top_windows().into_iter().find(|w| {
            w.1 == "Notepad"
                && !before.contains(&(w.0 .0 as isize))
                && focus::process_elevation(w.3) == focus::Elevation::No
        })
    });
    let Some(np) = np else {
        ctx.record("Notepad", "start", Err("no new Notepad window".into()));
        return;
    };
    let top = np.0;
    sleep_ms(800);
    let (us, he) = (ctx.us, ctx.he);
    let m = ctx.map.clone();
    ctx.run("Notepad", "selection only", |c| {
        keyboard_case(
            c,
            top,
            "Notepad selection",
            "hello akuo world",
            &select_chars(6, 4),
            "hello שלום world",
            us,
            "Converted",
        )
    });
    ctx.run("Notepad", "line without selection", |c| {
        keyboard_case(
            c,
            top,
            "Notepad line",
            "akuo nv bannk?",
            &|c: &Ctx| c.keys(&[], VK_HOME, 1),
            &convert("akuo nv bannk?", &m),
            us,
            "Converted",
        )
    });
    ctx.run("Notepad", "hebrew line to english", |c| {
        keyboard_case(
            c,
            top,
            "Notepad hebrew",
            "שלום, מה שלומך?",
            &|_: &Ctx| {},
            "akuo' nv akunl?",
            he,
            "Converted",
        )
    });
    ctx.run("Notepad", "middle line of three", |c| {
        keyboard_case(
            c,
            top,
            "Notepad middle line",
            "first line\nakuo nv bannk\nlast line",
            &caret_on_line(1),
            "first line\nשלום מה נשממל\nlast line",
            us,
            "Converted",
        )
    });
    let line50 = "akuo nv bannk? vnjhr 1/5 hhh akuo nv bannk? abcdef";
    ctx.run("Notepad", "50-character line, 5 presses (7.1)", |c| {
        let mut times = Vec::new();
        for i in 0..5 {
            let (text, expect) = if i % 2 == 0 {
                (line50.to_string(), convert(line50, &c.map))
            } else {
                (convert(line50, &c.map), line50.to_string())
            };
            let start = if i % 2 == 0 { us } else { he };
            keyboard_case(
                c,
                top,
                "Notepad 50 chars",
                &text,
                &|_: &Ctx| {},
                &expect,
                start,
                "Converted",
            )?;
            times.push(c.timings.last().map(|t| t.1).unwrap_or(0));
        }
        let avg = times.iter().sum::<u128>() / times.len() as u128;
        Ok(format!(
            "Bavel times {times:?} ms, average {avg} ms, worst {} ms",
            times.iter().max().unwrap()
        ))
    });
    // Leave Notepad empty and close it.
    if win::force_foreground(top) {
        ctx.keys(&[VK_CTRL], VK_A, 1);
        ctx.keys(&[], VK_DELETE, 1);
    }
    win::post(top, WM_CLOSE, 0, 0);
    sleep_ms(500);
}

fn scenarios_chrome(ctx: &mut Ctx) {
    if !ctx.filter.is_empty() && !ctx.filter.iter().any(|f| "Chrome".contains(f.as_str())) {
        return;
    }
    let chrome = [
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
        "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists());
    let Some(chrome) = chrome else {
        ctx.info("Chrome", "start", "Chrome is not installed".into());
        return;
    };
    let profile = std::env::temp_dir().join("bavel-sim-chrome");
    let page = ctx.root.join("crates/bavel-sim/assets/sim.html");
    let url = format!("file:///{}", page.display().to_string().replace('\\', "/"));
    let child = Command::new(chrome)
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-sync",
            "--new-window",
        ])
        .arg(&url)
        .spawn();
    let Ok(_child) = child else {
        ctx.info("Chrome", "start", "could not start Chrome".into());
        return;
    };
    let w = wait(15000, || {
        win::top_windows()
            .into_iter()
            .find(|w| w.1 == "Chrome_WidgetWin_1" && w.2.contains("Bavel Sim"))
    });
    let Some(w) = w else {
        ctx.record(
            "Chrome",
            "start",
            Err("Chrome window with the test page not found".into()),
        );
        return;
    };
    let top = w.0;
    sleep_ms(1500);
    let goto = move |c: &Ctx, id: &str| {
        win::force_foreground(top);
        send_vk_combo(&[VK_CTRL], 0x4C); // Ctrl+L
        sleep_ms(150);
        type_text(&format!("{url}#{id}"));
        send_vk_combo(&[], VK_RETURN);
        sleep_ms(500);
        let _ = c;
    };
    let (us, he) = (ctx.us, ctx.he);
    let m = ctx.map.clone();
    ctx.run("Chrome", "textarea selection", |c| {
        goto(c, "ta");
        keyboard_case(
            c,
            top,
            "Chrome textarea selection",
            "hello akuo world",
            &select_chars(6, 4),
            "hello שלום world",
            us,
            "Converted",
        )
    });
    ctx.run("Chrome", "textarea line", |c| {
        goto(c, "ta");
        keyboard_case(
            c,
            top,
            "Chrome textarea line",
            "first line\nakuo nv bannk\nlast line",
            &caret_on_line(1),
            "first line\nשלום מה נשממל\nlast line",
            us,
            "Converted",
        )
    });
    ctx.run("Chrome", "input field, hebrew to english", |c| {
        goto(c, "in");
        keyboard_case(
            c,
            top,
            "Chrome input",
            "שלום, מה שלומך?",
            &|_: &Ctx| {},
            "akuo' nv akunl?",
            he,
            "Converted",
        )
    });
    ctx.run("Chrome", "contenteditable", |c| {
        goto(c, "ce");
        keyboard_case(
            c,
            top,
            "Chrome contenteditable",
            "akuo nv bannk?",
            &|_: &Ctx| {},
            &convert("akuo nv bannk?", &m),
            us,
            "Converted",
        )
    });
    ctx.run(
        "Chrome",
        "password field: nothing copied, nothing changed",
        |c| {
            goto(c, "pw");
            ensure(win::force_foreground(top), "focus")?;
            type_text("akuo");
            let s = c.sentinel();
            c.mark();
            c.press_hotkey();
            let (o, _) = c.wait_outcome(5000).ok_or("no outcome")?;
            ensure(o == "NoText", format!("outcome {o}"))?;
            ensure(
                c.clip_text().as_deref() == Some(s.as_str()),
                "clipboard changed",
            )?;
            Ok("outcome NoText; clipboard restored".into())
        },
    );
    let line50 = "akuo nv bannk? vnjhr 1/5 hhh akuo nv bannk? abcdef";
    ctx.run("Chrome", "50-character line, 5 presses (7.1)", |c| {
        goto(c, "in");
        let mut times = Vec::new();
        for i in 0..5 {
            let (text, expect) = if i % 2 == 0 {
                (line50.to_string(), convert(line50, &c.map))
            } else {
                (convert(line50, &c.map), line50.to_string())
            };
            let start = if i % 2 == 0 { us } else { he };
            keyboard_case(
                c,
                top,
                "Chrome 50 chars",
                &text,
                &|_: &Ctx| {},
                &expect,
                start,
                "Converted",
            )?;
            times.push(c.timings.last().map(|t| t.1).unwrap_or(0));
        }
        let avg = times.iter().sum::<u128>() / times.len() as u128;
        Ok(format!("Bavel times {times:?} ms, average {avg} ms"))
    });
    win::post(top, WM_CLOSE, 0, 0);
    sleep_ms(1500);
}

fn scenarios_word(ctx: &mut Ctx) {
    if !ctx.filter.is_empty() && !ctx.filter.iter().any(|f| "Word".contains(f.as_str())) {
        return;
    }
    let mut word = match Office::start(&ctx.root, "word") {
        Ok(w) => w,
        Err(e) => {
            ctx.record("Word", "start", Err(e));
            return;
        }
    };
    let top = word.hwnd;
    sleep_ms(2000);
    let (us, he) = (ctx.us, ctx.he);
    let mut word_case =
        |c: &mut Ctx, name: &str, text: &str, place: &dyn Fn(&Ctx), expect: &str, start: u64| {
            let r = (|| -> R {
                word.set(text)?;
                ensure(win::force_foreground(top), "focus Word")?;
                sleep_ms(300);
                place(c);
                if name == "selection" {
                    // Arrow keys move the other way in a right-to-left paragraph,
                    // so the selection is made through COM.
                    word.call("sel 6 4")?;
                }
                sleep_ms(150);
                ensure(c.set_layout(start), "starting layout")?;
                let s = c.sentinel();
                c.mark();
                let t = Instant::now();
                c.press_hotkey();
                let layout = c.expected_layout(&changed_part(text, expect), start);
                let (o, ms) = c.wait_outcome(8000).ok_or("no outcome")?;
                let wall = t.elapsed().as_millis();
                ensure(o == "Converted", format!("outcome {o}"))?;
                sleep_ms(300);
                ensure(
                    c.clip_text().as_deref() == Some(s.as_str()),
                    format!("clipboard not restored: {:?}", c.clip_text()),
                )?;
                let got = word.get()?;
                ensure(
                    norm(&got) == norm(expect),
                    format!("text {:?}, expected {:?}", norm(&got), norm(expect)),
                )?;
                let l = c.focused_layout();
                ensure(
                    l as u32 == layout as u32,
                    format!("layout {}", c.layout_name(l)),
                )?;
                c.timings.push((format!("Word {name}"), ms));
                Ok(format!(
                    "{:?} -> {:?}; Bavel {ms} ms, wall {wall} ms; paragraph mark kept",
                    norm(text),
                    norm(expect)
                ))
            })();
            c.record("Word", name, r);
        };
    word_case(
        ctx,
        "english paragraph, no selection",
        "akuo nv bannk?\rsecond paragraph",
        &|c: &Ctx| {
            c.keys(&[VK_CTRL], VK_HOME, 1);
            c.keys(&[], VK_RIGHT, 3);
        },
        "שלום מה נשממל?\rsecond paragraph",
        us,
    );
    word_case(
        ctx,
        "hebrew paragraph, no selection",
        "first\rשלום, מה שלומך?",
        &|c: &Ctx| {
            c.keys(&[VK_CTRL], VK_END, 1);
        },
        "first\rakuo' nv akunl?",
        he,
    );
    word_case(
        ctx,
        "selection",
        "hello akuo world",
        &|_: &Ctx| {},
        "hello שלום world",
        us,
    );
    let line50 = "akuo nv bannk? vnjhr 1/5 hhh akuo nv bannk? abcdef";
    let conv = convert(line50, &ctx.map);
    word_case(
        ctx,
        "50-character line (7.1)",
        line50,
        &|c: &Ctx| {
            c.keys(&[VK_CTRL], VK_HOME, 1);
        },
        &conv,
        us,
    );
    word.quit();
}

fn scenarios_excel(ctx: &mut Ctx) {
    if !ctx.filter.is_empty() && !ctx.filter.iter().any(|f| "Excel".contains(f.as_str())) {
        return;
    }
    let mut xl = match Office::start(&ctx.root, "excel") {
        Ok(w) => w,
        Err(e) => {
            ctx.record("Excel", "start", Err(e));
            return;
        }
    };
    let top = xl.hwnd;
    sleep_ms(2000);
    let us = ctx.us;
    let r = (|| -> R {
        xl.set("akuo nv bannk?")?;
        ensure(win::force_foreground(top), "focus Excel")?;
        sleep_ms(300);
        send_vk_combo(&[], VK_F2); // edit mode, caret at the end
        sleep_ms(300);
        ensure(ctx.set_layout(us), "starting layout")?;
        let s = ctx.sentinel();
        ctx.mark();
        ctx.press_hotkey();
        let (o, ms) = ctx.wait_outcome(8000).ok_or("no outcome")?;
        sleep_ms(300);
        send_vk_combo(&[], VK_RETURN); // commit the cell
        sleep_ms(300);
        let got = xl.get()?;
        ensure(o == "Converted", format!("outcome {o}"))?;
        ensure(
            ctx.clip_text().as_deref() == Some(s.as_str()),
            "clipboard not restored",
        )?;
        let want = convert("akuo nv bannk?", &ctx.map);
        ensure(got == want, format!("cell {got:?}, expected {want:?}"))?;
        Ok(format!("cell in edit mode: {got:?}; Bavel {ms} ms, through the Excel profile (commit, copy the cell, paste into it; D43)"))
    })();
    ctx.record("Excel", "cell in edit mode (decides 5.5)", r);
    xl.quit();
}

fn scenarios_probe(ctx: &mut Ctx) {
    if !ctx.selected("Probe", "probe") {
        return;
    }
    ctx.stop_bavel();
    let home = ctx.home.clone();
    ctx.home = home.join("probe-home");
    ctx.write_config("F10", "");
    let csv = ctx.home.join("probe.csv");
    let _ = std::fs::remove_file(&csv);
    let r = (|| -> R {
        ctx.start_bavel(&["probe"])?;
        let w = ctx.edit;
        let rich = ctx.rich;
        let mut pressed = 0;
        for (win_, text) in [(w, "akuo selected"), (rich, "akuo rich")] {
            win::force_foreground(win_.top);
            win_.set_text(text);
            win_.select(0, 4);
            let s = ctx.sentinel();
            ctx.mark();
            ctx.press_hotkey();
            ctx.wait_log("probe ", 5000)
                .ok_or("no probe line in the log")?;
            pressed += 1;
            sleep_ms(100);
            ensure(win_.text() == text, "probe changed the text")?;
            ensure(
                ctx.clip_text().as_deref() == Some(s.as_str()),
                "probe left the clipboard changed",
            )?;
        }
        let rows = std::fs::read_to_string(&csv).map_err(|e| format!("probe.csv: {e}"))?;
        let lines: Vec<&str> = rows.lines().collect();
        ensure(
            lines.len() == pressed + 1,
            format!("{} lines in probe.csv", lines.len()),
        )?;
        Ok(format!(
            "{} rows; text and clipboard untouched. Sample: {}",
            pressed, lines[1]
        ))
    })();
    ctx.stop_bavel();
    let probe_csv = std::fs::read_to_string(&csv).unwrap_or_default();
    ctx.home = home;
    ctx.record("Probe", "bavel probe writes one row per press (FR-9)", r);
    if !probe_csv.is_empty() {
        let _ = std::fs::write(ctx.root.join("docs/acceptance/probe-sample.csv"), probe_csv);
    }
    if let Err(e) = ctx.start_bavel(&[]) {
        ctx.record("Probe", "restart normal mode", Err(e));
    }
}

fn scenario_idle(ctx: &mut Ctx) {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if !ctx.selected("Performance", "idle") {
        return;
    }
    let Some(pid) = ctx.bavel.as_ref().map(|c| c.id()) else {
        return;
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return;
        };
        let times = |h| {
            let (mut a, mut b, mut k, mut u) = Default::default();
            let _ = GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u);
            let f = |t: windows::Win32::Foundation::FILETIME| {
                (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
            };
            f(k) + f(u)
        };
        let t0 = times(h);
        sleep_ms(5000);
        let t1 = times(h);
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let _ = GetProcessMemoryInfo(h, &mut pmc, pmc.cb);
        let cpu_ms = (t1 - t0) / 10_000;
        ctx.info(
            "Performance",
            "idle (7.1)",
            format!(
                "CPU over 5 s idle: {cpu_ms} ms; working set {:.1} MB; private bytes {:.1} MB",
                pmc.WorkingSetSize as f64 / 1048576.0,
                pmc.PagefileUsage as f64 / 1048576.0
            ),
        );
    }
}

fn write_report(ctx: &Ctx, started: Instant) {
    let pass = ctx.rows.iter().filter(|r| r.ok == Some(true)).count();
    let fail = ctx.rows.iter().filter(|r| r.ok == Some(false)).count();
    let mut s = String::new();
    s.push_str("# Simulation test report\n\n");
    s.push_str("Written by `bavel-sim` (crates/bavel-sim). Each row drove a real window with synthetic input, pressed the hotkey (F10 in these runs), and checked the text, the clipboard and the keyboard layout afterwards.\n\n");
    s.push_str(&format!(
        "| | |\n|---|---|\n| Bavel | `{}` |\n| Layouts | primary {:08X}, secondary {:08X} |\n| Result | {pass} passed, {fail} failed, {} informational |\n| Duration | {} s |\n\n",
        ctx.exe.display(),
        ctx.us as u32,
        ctx.he as u32,
        ctx.rows.len() - pass - fail,
        started.elapsed().as_secs()
    ));
    s.push_str("| Area | Scenario | Result | Detail |\n|---|---|---|---|\n");
    for r in &ctx.rows {
        let res = match r.ok {
            Some(true) => "pass",
            Some(false) => "**FAIL**",
            None => "info",
        };
        s.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            r.group,
            r.name,
            res,
            r.detail.replace('|', "\\|").replace('\n', " ")
        ));
    }
    let path = ctx.root.join("docs/acceptance/simulation-report.md");
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let _ = std::fs::write(&path, s);
    println!("\n{pass} passed, {fail} failed. Report: {}", path.display());
}

pub fn main() -> i32 {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let exe_arg = args.iter().position(|a| a == "--exe").map(|i| {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        args.drain(i..=(i + 1).min(args.len() - 1));
        v
    });
    let me = std::env::current_exe().unwrap();
    let exe = exe_arg
        .map(PathBuf::from)
        .unwrap_or_else(|| me.with_file_name("bavel.exe"));
    let root = me
        .ancestors()
        .find(|p| p.join("SPEC.md").exists())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let installed = layouts::installed();
    let us = installed
        .iter()
        .copied()
        .find(|&h| h as u32 & 0xFFFF == 0x0409);
    let he = installed
        .iter()
        .copied()
        .find(|&h| primary_lang(h) == LANG_HEBREW);
    let (Some(us), Some(he)) = (us, he) else {
        eprintln!("needs US English and Hebrew layouts installed");
        return 2;
    };
    if win::find_window("Bavel.Main").is_some() {
        eprintln!("another Bavel is running; stop it first (the simulation starts its own)");
        return 2;
    }
    let home = std::env::temp_dir().join(format!("bavel-sim-{}", std::process::id()));
    let (edit, rich) = win::spawn_edit_windows();
    let mut ctx = Ctx {
        exe,
        root,
        home,
        bavel: None,
        log_pos: 0,
        clip: Clipboard::new().expect("clipboard window"),
        map: layouts::build_map(us, he),
        us,
        he,
        rows: Vec::new(),
        filter: args,
        edit,
        rich,
        hotkey_vk: VK_F10,
        timings: Vec::new(),
        counter: 0,
    };
    crate::guard::start();
    win::sleep_ms(300);
    let started = Instant::now();
    ctx.write_config("F10", "");
    if let Err(e) = ctx.start_bavel(&[]) {
        eprintln!("{e}");
        return 2;
    }
    let original_clip = ctx.clip.backup().ok();

    if let Some(i) = ctx.filter.iter().position(|f| f == "live") {
        let title = ctx.filter.get(i + 1).cloned().unwrap_or_default();
        let group = ctx
            .filter
            .get(i + 2)
            .cloned()
            .unwrap_or_else(|| "Live".into());
        ctx.filter.clear();
        live(&mut ctx, &title, &group);
        ctx.stop_bavel();
        for r in &ctx.rows {
            println!("{} {} {:?} {}", r.group, r.name, r.ok, r.detail);
        }
        return i32::from(ctx.rows.iter().any(|r| r.ok == Some(false)));
    }
    if ctx.filter.iter().any(|f| f == "probe-apps") {
        probe_apps(&mut ctx);
        ctx.stop_bavel();
        let failed = ctx.rows.iter().any(|r| r.ok == Some(false));
        return i32::from(failed);
    }
    scenarios_edit(&mut ctx);
    scenarios_clipboard(&mut ctx);
    scenarios_app_shell(&mut ctx);
    scenarios_guarded(&mut ctx);
    scenarios_notepad(&mut ctx);
    scenarios_chrome(&mut ctx);
    scenarios_word(&mut ctx);
    scenarios_excel(&mut ctx);
    scenarios_hotkeys(&mut ctx);
    scenario_idle(&mut ctx);
    scenarios_probe(&mut ctx);

    ctx.stop_bavel();
    if ctx.selected("Uninstall", "uninstall") {
        let r = (|| -> R {
            let home = ctx.home.join("uninstall-home");
            std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
            std::fs::write(
                home.join("config.toml"),
                "hotkey = \"F10\"
",
            )
            .map_err(|e| e.to_string())?;
            let out = Command::new(&ctx.exe)
                .arg("--uninstall")
                .env("BAVEL_HOME", &home)
                .output()
                .map_err(|e| e.to_string())?;
            ensure(
                out.status.success(),
                format!(
                    "exit {:?}: {}",
                    out.status.code(),
                    String::from_utf8_lossy(&out.stdout)
                ),
            )?;
            ensure(!home.exists(), "settings folder still there")?;
            Ok(String::from_utf8_lossy(&out.stdout)
                .trim()
                .replace('\n', "; "))
        })();
        ctx.record(
            "Uninstall",
            "--uninstall removes the Run value and the folder",
            r,
        );
    }
    if let Some(b) = original_clip {
        let _ = ctx.clip.restore(&b);
    }
    write_report(&ctx, started);
    let failed = ctx.rows.iter().any(|r| r.ok == Some(false));
    i32::from(failed)
}

/// `bavel probe` in real applications. Not part of the default run;
/// start it with the filter `probe-apps`. Each application gets presses with
/// a selection and without one; the rows land in
/// `docs/measurements/uia-probe.csv`.
pub fn probe_apps(ctx: &mut Ctx) {
    ctx.stop_bavel();
    let home = ctx.home.clone();
    ctx.home = home.join("probe-apps");
    ctx.write_config("F10", "");
    let csv = ctx.home.join("probe.csv");
    let _ = std::fs::remove_file(&csv);
    if let Err(e) = ctx.start_bavel(&["probe"]) {
        ctx.record("Probe apps", "start", Err(e));
        return;
    }
    let text = "akuo nv bannk? vnjhr 1/5 hhh";
    // Press with a selection (first word) and without one, three times each.
    let presses = |c: &mut Ctx, app: &str| -> R {
        for _ in 0..3 {
            for selected in [true, false] {
                c.keys(&[VK_CTRL], VK_HOME, 1);
                if selected {
                    c.keys(&[VK_SHIFT], VK_RIGHT, 4);
                } else {
                    c.keys(&[], VK_RIGHT, 2);
                }
                sleep_ms(150);
                c.mark();
                c.press_hotkey();
                c.wait_log("probe ", 6000)
                    .ok_or(format!("{app}: no probe line"))?;
                sleep_ms(200);
            }
        }
        Ok(format!("{app}: 6 presses"))
    };
    let prepare = |c: &mut Ctx, top: HWND| -> Result<(), String> {
        ensure(win::force_foreground(top), "focus")?;
        sleep_ms(300);
        c.keys(&[VK_CTRL], VK_A, 1);
        c.set_clip_text(text);
        sleep_ms(50);
        c.keys(&[VK_CTRL], VK_V, 1);
        sleep_ms(300);
        Ok(())
    };

    // Notepad.
    let before: Vec<isize> = win::top_windows()
        .iter()
        .filter(|w| w.1 == "Notepad")
        .map(|w| w.0 .0 as isize)
        .collect();
    let _ = Command::new("notepad.exe").spawn();
    let np = wait(8000, || {
        win::top_windows().into_iter().find(|w| {
            w.1 == "Notepad"
                && !before.contains(&(w.0 .0 as isize))
                && focus::process_elevation(w.3) == focus::Elevation::No
        })
    });
    let r = (|| -> R {
        let np = np.clone().ok_or("no Notepad window")?;
        sleep_ms(800);
        prepare(ctx, np.0)?;
        let r = presses(ctx, "Notepad");
        ctx.keys(&[VK_CTRL], VK_A, 1);
        ctx.keys(&[], VK_DELETE, 1);
        r
    })();
    if let Some(np) = np {
        win::post(np.0, WM_CLOSE, 0, 0);
    }
    ctx.record("Probe apps", "Notepad", r);

    // Chrome, separate profile.
    let page = ctx.root.join("crates/bavel-sim/assets/sim.html");
    let url = format!(
        "file:///{}#ta",
        page.display().to_string().replace('\\', "/")
    );
    let profile = std::env::temp_dir().join("bavel-sim-chrome");
    let _ = Command::new("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--new-window",
        ])
        .arg(&url)
        .spawn();
    let ch = wait(15000, || {
        win::top_windows()
            .into_iter()
            .find(|w| w.1 == "Chrome_WidgetWin_1" && w.2.contains("Bavel Sim"))
    });
    let r = (|| -> R {
        let ch = ch.clone().ok_or("no Chrome window")?;
        sleep_ms(1500);
        prepare(ctx, ch.0)?;
        presses(ctx, "Chrome")
    })();
    if let Some(ch) = ch {
        win::post(ch.0, WM_CLOSE, 0, 0);
    }
    ctx.record("Probe apps", "Chrome", r);

    // Word through COM.
    let r = (|| -> R {
        let mut word = Office::start(&ctx.root, "word")?;
        sleep_ms(2000);
        let r = (|| -> R {
            word.set(text)?;
            ensure(win::force_foreground(word.hwnd), "focus Word")?;
            sleep_ms(300);
            presses(ctx, "Word")
        })();
        word.quit();
        r
    })();
    ctx.record("Probe apps", "Word", r);

    // VS Code, a new window on a scratch file.
    let file = std::env::temp_dir().join("bavel-probe-vscode.txt");
    let _ = std::fs::write(&file, format!("{text}\nsecond line\n"));
    let code = std::env::var("LOCALAPPDATA")
        .map(|l| format!("{l}\\Programs\\Microsoft VS Code\\Code.exe"))
        .unwrap_or_default();
    let _ = Command::new(&code).arg("-n").arg(&file).spawn();
    let vs = wait(20000, || {
        win::top_windows()
            .into_iter()
            .find(|w| w.2.contains("bavel-probe-vscode.txt"))
    });
    let r = (|| -> R {
        let vs = vs.clone().ok_or("no VS Code window")?;
        sleep_ms(3000);
        ensure(win::force_foreground(vs.0), "focus VS Code")?;
        sleep_ms(300);
        presses(ctx, "VS Code")
    })();
    if let Some(vs) = vs {
        win::post(vs.0, WM_CLOSE, 0, 0);
    }
    ctx.record("Probe apps", "VS Code", r);

    ctx.stop_bavel();
    if let Ok(rows) = std::fs::read_to_string(&csv) {
        let _ = std::fs::create_dir_all(ctx.root.join("docs/measurements"));
        let _ = std::fs::write(ctx.root.join("docs/measurements/uia-probe.csv"), rows);
    }
    ctx.home = home;
}

/// Run the line and selection cases in a field that is already focused in a
/// window whose title contains `title` (a Gmail compose body, a WhatsApp
/// message box). Single lines only, so no Enter is ever sent. The field is
/// emptied at the end.
pub fn live(ctx: &mut Ctx, title: &str, group: &str) {
    let find = || {
        win::top_windows()
            .into_iter()
            .find(|w| w.2.contains(title) && w.1 == "Chrome_WidgetWin_1")
    };
    let mut w = find();
    if w.is_none() {
        // The tab is open but not the active one: bring each Chrome window
        // forward, jump to its last tab, then step through its tabs.
        let chromes: Vec<HWND> = win::top_windows()
            .into_iter()
            .filter(|w| w.1 == "Chrome_WidgetWin_1" && w.2.ends_with("Google Chrome"))
            .map(|w| w.0)
            .collect();
        'outer: for h in chromes {
            if !win::force_foreground(h) {
                continue;
            }
            sleep_ms(200);
            ctx.keys(&[VK_CTRL], 0x39, 1); // Ctrl+9: last tab
            for _ in 0..40 {
                sleep_ms(250);
                w = find();
                if w.is_some() {
                    break 'outer;
                }
                ctx.keys(&[VK_CTRL], 0x09, 1); // Ctrl+Tab
            }
        }
    }
    let Some(w) = w else {
        ctx.record(
            group,
            "find window",
            Err(format!("no Chrome window titled *{title}*")),
        );
        return;
    };
    let top = w.0;
    let (us, he) = (ctx.us, ctx.he);
    let m = ctx.map.clone();
    ctx.run(group, "english line, no selection", |c| {
        keyboard_case(
            c,
            top,
            group,
            "akuo nv bannk?",
            &|c: &Ctx| c.keys(&[], VK_HOME, 1),
            &convert("akuo nv bannk?", &m),
            us,
            "Converted",
        )
    });
    ctx.run(group, "hebrew line, no selection", |c| {
        keyboard_case(
            c,
            top,
            group,
            "שלום, מה שלומך?",
            &|_: &Ctx| {},
            "akuo' nv akunl?",
            he,
            "Converted",
        )
    });
    ctx.run(group, "selection only", |c| {
        keyboard_case(
            c,
            top,
            group,
            "hello akuo world",
            &select_chars(6, 4),
            "hello שלום world",
            us,
            "Converted",
        )
    });
    if win::force_foreground(top) {
        ctx.keys(&[VK_CTRL], VK_A, 1);
        ctx.keys(&[], VK_DELETE, 1);
        if group == "VS Code" {
            // A scratch file: save it empty so closing the window asks nothing.
            ctx.keys(&[VK_CTRL], 0x53, 1);
            sleep_ms(500);
            win::post(top, WM_CLOSE, 0, 0);
        }
    }
}
