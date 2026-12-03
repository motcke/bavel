//! `bavel probe`: one CSV row per press in `%APPDATA%\Bavel\probe.csv` (FR-9).

use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bavel_win::apps::Profile;
use bavel_win::clipboard::{self, Clipboard};
use bavel_win::focus;
use bavel_win::input::{self, KEY_C, MOD_CTRL};
use bavel_win::probe::{Measurement, Probe};

use crate::config::{self, Settings};

pub fn run(p: &mut Probe, clip: &Clipboard, settings: &Settings) {
    input::wait_modifiers_released(Duration::from_secs(1));
    let f = focus::current();
    let image = f.as_ref().map(|f| f.image.clone()).unwrap_or_default();
    let skip = match &f {
        None => Some("no focus"),
        Some(f) if f.profile == Profile::Terminal => Some("terminal"),
        Some(f) if f.is_elevated() && !focus::self_elevated() => Some("elevated"),
        _ => None,
    };

    let (m, clip_us, clip_result) = if let Some(reason) = skip {
        (Measurement::default(), 0, reason.to_string())
    } else {
        let m = p.measure();
        // For comparison: Ctrl+C to clipboard change (FR-9.2). Never pastes; restores (FR-9.4).
        let (us, result) = match clip.backup() {
            Ok(backup) => {
                let seq = clipboard::sequence();
                let t = Instant::now();
                input::send_combo(&[MOD_CTRL], KEY_C);
                let changed = clipboard::wait_sequence_change(
                    seq,
                    Duration::from_millis(settings.copy_timeout_ms),
                );
                let us = t.elapsed().as_micros();
                let len = if changed {
                    clip.read_text().ok().flatten().map(|s| s.chars().count())
                } else {
                    None
                };
                if clipboard::sequence() != seq {
                    let _ = clip.restore(&backup);
                }
                (
                    us,
                    match (changed, len) {
                        (false, _) => "no change".to_string(),
                        (true, Some(n)) => format!("len={n}"),
                        (true, None) => "no text".to_string(),
                    },
                )
            }
            Err(e) => (0, format!("{e}")),
        };
        (m, us, result)
    };

    let path = config::data_dir().join("probe.csv");
    let new = !path.exists();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let row = format!("{now},{image},{},{clip_us},{clip_result}\n", m.csv());
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        Ok(mut file) => {
            if new {
                let _ = writeln!(
                    file,
                    "unix_time,process,{},clipboard_copy_us,clipboard",
                    Measurement::CSV_HEADER
                );
            }
            let _ = file.write_all(row.as_bytes());
        }
        Err(e) => log::warn!("probe.csv: {e}"),
    }
    log::info!("probe {image}: {}", row.trim_end());
}
