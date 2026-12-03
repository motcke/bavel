//! Small file logger: `bavel-<computer>.log` in the log folder, rotated at 1 MB
//! (SPEC 6.1, D49). The folder can change on "Reload settings".

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1024 * 1024;

struct State {
    path: PathBuf,
    file: Option<File>,
}

struct FileLogger {
    state: Mutex<State>,
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();
/// Level written to the file. The global max level is at least Debug, so the
/// diagnostics record (D47) sees debug messages during a press.
static FILE_LEVEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(3);

fn timestamp() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // UTC, enough to order lines; avoids pulling in a time crate.
    let secs = d.as_secs();
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    let days = secs / 86400;
    format!("d{days} {h:02}:{m:02}:{s:02}.{:03}Z", d.subsec_millis())
}

fn open(path: &PathBuf) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

impl State {
    fn rotate_if_needed(&mut self) {
        let big = self
            .file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map(|m| m.len() >= MAX_BYTES)
            .unwrap_or(false);
        if big {
            self.file = None;
            let old = self.path.with_extension("log.1");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&self.path, &old);
            self.file = open(&self.path);
        }
    }
}

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::max_level()
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        if r.level() <= log::Level::Debug && crate::diag::active() {
            crate::diag::note(r.level(), &r.args().to_string());
        }
        if r.level() as usize > FILE_LEVEL.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        if st.file.is_none() {
            st.file = open(&st.path);
        }
        st.rotate_if_needed();
        if let Some(f) = st.file.as_mut() {
            let _ = writeln!(f, "{} {:5} {}", timestamp(), r.level(), r.args());
        }
    }

    fn flush(&self) {
        if let Ok(mut st) = self.state.lock() {
            if let Some(f) = st.file.as_mut() {
                let _ = f.flush();
            }
        }
    }
}

/// Install the logger, or point it at a new file and level.
pub fn init(path: PathBuf, level: log::LevelFilter) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let logger = LOGGER.get_or_init(|| FileLogger {
        state: Mutex::new(State {
            path: path.clone(),
            file: None,
        }),
    });
    if let Ok(mut st) = logger.state.lock() {
        if st.path != path {
            st.file = None;
            st.path = path;
        }
    }
    let _ = log::set_logger(logger);
    FILE_LEVEL.store(level as usize, std::sync::atomic::Ordering::Relaxed);
    log::set_max_level(level.max(log::LevelFilter::Debug));
}
