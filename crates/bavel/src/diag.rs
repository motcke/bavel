//! Diagnostics: one JSON line per event in `events-<computer>.jsonl` in the log folder
//! (decision D47). Meant to be read later to check that Bavel works and to
//! investigate problems, by a person or by `bavel --report`.
//!
//! A press record collects fields set by the worker, plus every log message at
//! debug level or above written on the worker thread while the press runs.
//! The converted text itself is never recorded: only lengths. Trace-level log
//! lines, which do hold text, are not collected.

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::config;

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const KEEP: usize = 3;

struct Rec {
    fields: Vec<(&'static str, String)>,
    notes: Vec<String>,
}

thread_local! {
    static CUR: RefCell<Option<Rec>> = const { RefCell::new(None) };
}

static WRITE: Mutex<()> = Mutex::new(());
/// Folder of the log and events files (`log_folder`, D49). `None` until set up.
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The `diagnostics` setting.
static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Apply the logging settings: the log file, the events folder and the
/// diagnostics switch. Called at startup and on "Reload settings". Returns a
/// message when `log_folder` could not be used.
pub fn setup(s: &config::Settings) -> Option<String> {
    let (dir, problem) = config::log_dir(s);
    crate::logger::init(
        dir.join(format!("bavel-{}.log", config::computer_name())),
        s.log_filter(),
    );
    if let Ok(mut d) = DIR.lock() {
        *d = Some(dir);
    }
    ENABLED.store(s.diagnostics, std::sync::atomic::Ordering::Relaxed);
    problem
}

fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The log folder in use.
pub fn dir() -> PathBuf {
    DIR.lock()
        .ok()
        .and_then(|d| d.clone())
        .unwrap_or_else(config::data_dir)
}

pub fn path() -> PathBuf {
    dir().join(format!("events-{}.jsonl", config::computer_name()))
}

fn rotated(i: usize) -> PathBuf {
    dir().join(format!("events-{}.{i}.jsonl", config::computer_name()))
}

/// Every events file in the log folder, from every computer that writes
/// there, older files first. `events.jsonl` from v1.0.0 is included.
pub fn files() -> Vec<PathBuf> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    n.starts_with("events") && n.ends_with(".jsonl")
                })
                .map(|p| {
                    let t = std::fs::metadata(&p)
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (t, p)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.into_iter().map(|(_, p)| p).collect()
}

pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Local time, `2026-12-02T08:31:05.123`.
fn now() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

fn write_line(line: &str) {
    let Ok(_g) = WRITE.lock() else { return };
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&p)
        .map(|m| m.len() >= MAX_BYTES)
        .unwrap_or(false)
    {
        for i in (1..KEEP).rev() {
            let from = if i == 1 { p.clone() } else { rotated(i - 1) };
            let _ = std::fs::remove_file(rotated(i));
            let _ = std::fs::rename(&from, rotated(i));
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{line}");
    }
}

/// A lifecycle event: start, reload, hotkey change, exit, problems outside a press.
pub fn event(kind: &str, fields: &[(&str, String)]) {
    if !enabled() {
        return;
    }
    let mut line = format!(
        "{{\"ts\":{},\"pc\":{},\"event\":{}",
        json_str(&now()),
        json_str(&config::computer_name()),
        json_str(kind)
    );
    for (k, v) in fields {
        line.push_str(&format!(",{}:{}", json_str(k), json_str(v)));
    }
    line.push('}');
    write_line(&line);
}

/// Start collecting a press on this thread.
pub fn begin() {
    if !enabled() {
        return;
    }
    CUR.with(|c| {
        *c.borrow_mut() = Some(Rec {
            fields: Vec::new(),
            notes: Vec::new(),
        })
    });
}

pub fn active() -> bool {
    CUR.with(|c| c.try_borrow().map(|b| b.is_some()).unwrap_or(false))
}

fn put(k: &'static str, json_value: String) {
    CUR.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            if let Some(r) = b.as_mut() {
                r.fields.retain(|f| f.0 != k);
                r.fields.push((k, json_value));
            }
        }
    });
}

pub fn set_str(k: &'static str, v: &str) {
    put(k, json_str(v));
}

pub fn set_num(k: &'static str, v: impl std::fmt::Display) {
    put(k, v.to_string());
}

pub fn set_bool(k: &'static str, v: bool) {
    put(k, v.to_string());
}

/// A log message during the press (called by the logger).
pub fn note(level: log::Level, msg: &str) {
    CUR.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            if let Some(r) = b.as_mut() {
                if r.notes.len() < 40 {
                    r.notes.push(format!("{level}: {msg}"));
                }
            }
        }
    });
}

/// Finish the press and write its line.
pub fn end(outcome: &str, total_ms: u128, steps: &str) {
    let rec = CUR.with(|c| c.borrow_mut().take());
    let Some(rec) = rec else { return };
    let mut line = format!(
        "{{\"ts\":{},\"pc\":{},\"event\":\"press\",\"version\":{},\"outcome\":{},\"total_ms\":{total_ms},\"steps\":{}",
        json_str(&now()),
        json_str(&config::computer_name()),
        json_str(env!("CARGO_PKG_VERSION")),
        json_str(outcome),
        json_str(steps)
    );
    for (k, v) in &rec.fields {
        line.push_str(&format!(",{}:{v}", json_str(k)));
    }
    let notes: Vec<String> = rec.notes.iter().map(|n| json_str(n)).collect();
    line.push_str(&format!(",\"notes\":[{}]}}", notes.join(",")));
    write_line(&line);
}

// ------------------------------------------------------------------ report

/// Value of a top-level key in one of our own JSON lines (flat objects with
/// string, number and boolean values, plus the `notes` array, which is skipped).
pub fn get(line: &str, key: &str) -> Option<String> {
    let pat = format!("{}:", json_str(key));
    let i = line.find(&pat)? + pat.len();
    let rest = &line[i..];
    if let Some(s) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let h: String = chars.by_ref().take(4).collect();
                        out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                    }
                    o => out.push(o),
                },
                c => out.push(c),
            }
        }
        None
    } else {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

fn notes_of(line: &str) -> String {
    line.find("\"notes\":[")
        .map(|i| line[i + 9..].trim_end_matches(['}', ']']).to_string())
        .unwrap_or_default()
}

/// `bavel --report [days]`: a summary of the event files.
pub fn report(days: Option<u32>) -> String {
    let mut lines = Vec::new();
    for f in files() {
        if let Ok(t) = std::fs::read_to_string(&f) {
            lines.extend(t.lines().map(|l| l.to_string()));
        }
    }
    let since = days.map(|d| {
        // Compare on the date part only; good enough for a summary.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let today = t.wYear as i64 * 372 + t.wMonth as i64 * 31 + t.wDay as i64;
        today - d as i64
    });
    let day_of = |ts: &str| -> i64 {
        let p = |a: usize, b: usize| {
            ts.get(a..b)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0)
        };
        p(0, 4) * 372 + p(5, 7) * 31 + p(8, 10)
    };
    let lines: Vec<&String> = lines
        .iter()
        .filter(|l| match (since, get(l, "ts")) {
            (Some(s), Some(ts)) => day_of(&ts) >= s,
            _ => true,
        })
        .collect();

    use std::collections::BTreeMap;
    let mut by: BTreeMap<(String, String, String), Vec<u128>> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut presses = 0;
    for l in &lines {
        if get(l, "event").as_deref() != Some("press") {
            if let Some(kind) = get(l, "event") {
                if kind != "start" && kind != "exit" && kind != "reload" {
                    problems.push(format!(
                        "{} {} {kind}",
                        get(l, "ts").unwrap_or_default(),
                        get(l, "pc").unwrap_or_else(|| "-".into())
                    ));
                }
            }
            continue;
        }
        presses += 1;
        let pc = get(l, "pc").unwrap_or_else(|| "-".into());
        let app = get(l, "app").unwrap_or_else(|| "-".into());
        let outcome = get(l, "outcome").unwrap_or_default();
        let ms: u128 = get(l, "total_ms").and_then(|s| s.parse().ok()).unwrap_or(0);
        by.entry((pc.clone(), app.clone(), outcome.clone()))
            .or_default()
            .push(ms);
        let notes = notes_of(l);
        let normal = matches!(
            outcome.as_str(),
            "Converted" | "NoText" | "Unchanged" | "Terminal" | "Elevated"
        );
        let warn = notes.contains("WARN") || notes.contains("ERROR");
        let repeat = get(l, "repeat_s").is_some();
        if !normal || warn || repeat {
            problems.push(format!(
                "{} {pc} {app} {outcome}{}{} {}",
                get(l, "ts").unwrap_or_default(),
                if repeat {
                    " (pressed again on the same window)"
                } else {
                    ""
                },
                if warn { " WARN" } else { "" },
                notes.chars().take(300).collect::<String>()
            ));
        }
    }
    let mut out = format!(
        "Bavel events: {} lines, {presses} presses, files: {}\n\n",
        lines.len(),
        files()
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    out.push_str(
        "| Computer | App | Outcome | Count | Average ms | Slowest ms |\n|---|---|---|---|---|---|\n",
    );
    for ((pc, app, outcome), v) in &by {
        let avg = v.iter().sum::<u128>() / v.len().max(1) as u128;
        out.push_str(&format!(
            "| {pc} | {app} | {outcome} | {} | {avg} | {} |\n",
            v.len(),
            v.iter().max().unwrap_or(&0)
        ));
    }
    out.push_str(&format!("\nWorth a look ({}):\n", problems.len()));
    for p in problems.iter().rev().take(40) {
        out.push_str(&format!("  {p}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let line = format!(
            "{{\"ts\":{},\"n\":12,\"b\":true,\"s\":{}}}",
            json_str("2026-12-02T08:00:00.000"),
            json_str("a\"b\\c\nd\u{1}")
        );
        assert_eq!(get(&line, "n").as_deref(), Some("12"));
        assert_eq!(get(&line, "b").as_deref(), Some("true"));
        assert_eq!(get(&line, "s").as_deref(), Some("a\"b\\c\nd\u{1}"));
        assert_eq!(get(&line, "missing"), None);
    }
}
