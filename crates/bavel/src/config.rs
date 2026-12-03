//! Settings file `%APPDATA%\Bavel\config.toml` (SPEC 6.1).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::hotkey;
use bavel_win::layout_pair::LayoutSetting;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub enabled: bool,
    pub primary_layout: String,
    pub secondary_layout: String,
    pub switch_layout_after_convert: bool,
    pub restore_clipboard: bool,
    pub copy_timeout_ms: u64,
    pub paste_settle_ms: u64,
    pub paste_max_wait_ms: u64,
    pub beep: bool,
    pub log_level: String,
    pub diagnostics: bool,
    pub log_folder: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "F1".into(),
            enabled: true,
            primary_layout: "auto".into(),
            secondary_layout: "auto".into(),
            switch_layout_after_convert: true,
            restore_clipboard: true,
            copy_timeout_ms: 300,
            paste_settle_ms: 30,
            paste_max_wait_ms: 2000,
            beep: false,
            log_level: "info".into(),
            diagnostics: true,
            log_folder: String::new(),
        }
    }
}

pub const LOG_LEVELS: &[&str] = &["off", "error", "warn", "info", "debug", "trace"];

/// Allowed ranges of the millisecond settings, inclusive.
pub const COPY_TIMEOUT_RANGE: (u64, u64) = (20, 5000);
pub const PASTE_SETTLE_RANGE: (u64, u64) = (0, 2000);
pub const PASTE_MAX_WAIT_RANGE: (u64, u64) = (0, 5000);

impl Settings {
    pub fn hotkey_vk(&self) -> u16 {
        hotkey::parse(&self.hotkey).unwrap_or(0x70)
    }

    pub fn primary(&self) -> LayoutSetting {
        LayoutSetting::parse(&self.primary_layout).unwrap_or(LayoutSetting::Auto)
    }

    pub fn secondary(&self) -> LayoutSetting {
        LayoutSetting::parse(&self.secondary_layout).unwrap_or(LayoutSetting::Auto)
    }

    pub fn log_filter(&self) -> log::LevelFilter {
        match self.log_level.to_ascii_lowercase().as_str() {
            "off" => log::LevelFilter::Off,
            "error" => log::LevelFilter::Error,
            "info" => log::LevelFilter::Info,
            "debug" => log::LevelFilter::Debug,
            "trace" => log::LevelFilter::Trace,
            _ => log::LevelFilter::Warn,
        }
    }

    /// Replace bad values with defaults. Returns one message per bad value.
    pub fn validate(&mut self) -> Vec<String> {
        let d = Settings::default();
        let mut problems = Vec::new();
        if hotkey::parse(&self.hotkey).is_none() {
            problems.push(format!(
                "hotkey \"{}\" is not allowed; using {}",
                self.hotkey, d.hotkey
            ));
            self.hotkey = d.hotkey.clone();
        } else {
            // Normalise the spelling.
            self.hotkey = hotkey::name(self.hotkey_vk()).unwrap_or("F1").to_string();
        }
        for (name, v) in [
            ("primary_layout", &mut self.primary_layout),
            ("secondary_layout", &mut self.secondary_layout),
        ] {
            if LayoutSetting::parse(v).is_none() {
                problems.push(format!(
                    "{name} \"{v}\" is not \"auto\" or a hex layout id; using auto"
                ));
                *v = "auto".into();
            }
        }
        let ranges: [(&str, &mut u64, u64, u64, u64); 3] = [
            (
                "copy_timeout_ms",
                &mut self.copy_timeout_ms,
                COPY_TIMEOUT_RANGE.0,
                COPY_TIMEOUT_RANGE.1,
                d.copy_timeout_ms,
            ),
            (
                "paste_settle_ms",
                &mut self.paste_settle_ms,
                PASTE_SETTLE_RANGE.0,
                PASTE_SETTLE_RANGE.1,
                d.paste_settle_ms,
            ),
            (
                "paste_max_wait_ms",
                &mut self.paste_max_wait_ms,
                PASTE_MAX_WAIT_RANGE.0,
                PASTE_MAX_WAIT_RANGE.1,
                d.paste_max_wait_ms,
            ),
        ];
        for (name, v, lo, hi, def) in ranges {
            if *v < lo || *v > hi {
                problems.push(format!("{name} = {v} is outside {lo}..{hi}; using {def}"));
                *v = def;
            }
        }
        if !LOG_LEVELS.contains(&self.log_level.to_ascii_lowercase().as_str()) {
            problems.push(format!(
                "log_level \"{}\" is unknown; using info",
                self.log_level
            ));
            self.log_level = d.log_level.clone();
        }
        problems
    }

    /// The file content, with a comment per key.
    pub fn render(&self) -> String {
        format!(
            "# Bavel settings. Change them in the Settings window, or edit this file and choose \"Reload settings\" in the tray menu.\n\
             \n\
             # Hotkey: F1 to F12, Insert, Pause, ScrollLock.\n\
             hotkey = \"{}\"\n\
             # Bavel active.\n\
             enabled = {}\n\
             # English layout: \"auto\" (first English layout) or a hex layout id such as \"00000409\".\n\
             primary_layout = \"{}\"\n\
             # Other language: \"auto\" (first non-English layout) or a hex layout id such as \"0000040D\".\n\
             secondary_layout = \"{}\"\n\
             # Switch the window to the language of the last converted letter.\n\
             switch_layout_after_convert = {}\n\
             # Put the original clipboard content back after converting.\n\
             restore_clipboard = {}\n\
             # How long to wait for the copy, in milliseconds.\n\
             copy_timeout_ms = {}\n\
             # Wait at least this long after pasting before restoring the clipboard.\n\
             paste_settle_ms = {}\n\
             # Wait at most this long for the target to read the converted text.\n\
             paste_max_wait_ms = {}\n\
             # Beep on each conversion.\n\
             beep = {}\n\
             # Log file bavel.log next to this file: off, error, warn, info, debug, trace.\n\
             # (trace also writes the converted text; the events file never does.)\n\
             log_level = \"{}\"\n\
             # Diagnostics: one line per press in events-<computer>.jsonl, no text, only lengths.\n\
             diagnostics = {}\n\
             # Folder for bavel-<computer>.log and the events files. Empty: the folder of this file.\n\
             # Keep the single quotes; backslashes need no doubling inside them.\n\
             # Environment variables work, for example '%OneDrive%\\Bavel-logs'.\n\
             log_folder = {}\n",
            self.hotkey,
            self.enabled,
            self.primary_layout,
            self.secondary_layout,
            self.switch_layout_after_convert,
            self.restore_clipboard,
            self.copy_timeout_ms,
            self.paste_settle_ms,
            self.paste_max_wait_ms,
            self.beep,
            self.log_level,
            self.diagnostics,
            toml_path(&self.log_folder)
        )
    }
}

/// A path as a TOML value: a literal string in single quotes, where a
/// backslash is just a backslash, so a hand-edited `C:\Logs` stays correct.
/// A path with a single quote falls back to an escaped basic string.
fn toml_path(p: &str) -> String {
    if p.contains('\'') || p.contains('\n') {
        format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{p}'")
    }
}

/// Computer name for log file names, reduced to letters, digits, `-` and `_`.
pub fn computer_name() -> String {
    let raw = std::env::var("COMPUTERNAME").unwrap_or_default();
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "PC".to_string()
    } else {
        clean
    }
}

/// Expand `%NAME%` environment variables.
fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) if j > 0 => {
                let name = &after[..j];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The folder for the log and events files (D49): `log_folder` with
/// environment variables expanded, or the data folder when it is empty. If
/// the folder cannot be created, the data folder is used and a message is
/// returned for the tray.
pub fn log_dir(s: &Settings) -> (PathBuf, Option<String>) {
    let wanted = s.log_folder.trim();
    if wanted.is_empty() {
        return (data_dir(), None);
    }
    let dir = PathBuf::from(expand_env(wanted));
    match std::fs::create_dir_all(&dir) {
        Ok(()) => (dir, None),
        Err(e) => (
            data_dir(),
            Some(format!(
                "log_folder \"{}\" cannot be used ({e}); logging to {}",
                dir.display(),
                data_dir().display()
            )),
        ),
    }
}

/// Result of loading the settings file.
pub struct Loaded {
    pub settings: Settings,
    pub problems: Vec<String>,
    /// The file did not exist and was created with defaults (first run).
    pub created: bool,
}

/// Bavel's data folder: `BAVEL_HOME` when set (tests), else `%APPDATA%\Bavel`.
pub fn data_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("BAVEL_HOME") {
        return PathBuf::from(h);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Bavel")
}

/// True when `BAVEL_HOME` points Bavel at a test folder.
pub fn is_test_home() -> bool {
    std::env::var_os("BAVEL_HOME").is_some()
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.toml")
}

pub fn parse(text: &str) -> (Settings, Vec<String>) {
    match toml::from_str::<Settings>(text) {
        Ok(mut s) => {
            let p = s.validate();
            (s, p)
        }
        Err(e) => (
            Settings::default(),
            vec![format!(
                "settings file could not be read, using defaults: {e}"
            )],
        ),
    }
}

pub fn load(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let (settings, problems) = parse(&text);
            Loaded {
                settings,
                problems,
                created: false,
            }
        }
        Err(_) => {
            let settings = Settings::default();
            let mut problems = Vec::new();
            if let Err(e) = save(path, &settings) {
                problems.push(format!("could not create {}: {e}", path.display()));
            }
            Loaded {
                settings,
                problems,
                created: true,
            }
        }
    }
}

pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, s.render())
}

/// Read the settings file if it exists, without creating it.
pub fn load_existing(path: &Path) -> Option<Settings> {
    std::fs::read_to_string(path).ok().map(|t| parse(&t).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_parses_back() {
        let s = Settings::default();
        let (back, problems) = parse(&s.render());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, s);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let (s, p) = parse("hotkey = \"pause\"\nbeep = true\n");
        assert!(p.is_empty());
        assert_eq!(s.hotkey, "Pause");
        assert!(s.beep);
        assert_eq!(s.copy_timeout_ms, 300);
    }

    #[test]
    fn bad_values_fall_back() {
        let (s, p) = parse("hotkey = \"Ctrl+A\"\ncopy_timeout_ms = 1\nlog_level = \"loud\"\nprimary_layout = \"xyz\"\n");
        assert_eq!(p.len(), 4, "{p:?}");
        assert_eq!(s.hotkey, "F1");
        assert_eq!(s.copy_timeout_ms, 300);
        assert_eq!(s.log_level, "info");
        assert_eq!(s.primary_layout, "auto");
    }

    #[test]
    fn broken_toml() {
        let (s, p) = parse("hotkey = ");
        assert_eq!(p.len(), 1);
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn log_settings_round_trip() {
        let s = Settings {
            diagnostics: false,
            log_folder: "%OneDrive%\\Bavel \"logs\"".into(),
            ..Settings::default()
        };
        let (back, problems) = parse(&s.render());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, s);
        for folder in ["C:\\Logs\\bavel", "C:\\Bob's logs\\b"] {
            let s = Settings {
                log_folder: folder.into(),
                ..Settings::default()
            };
            let (back, problems) = parse(&s.render());
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(back.log_folder, folder);
        }
        // A hand-written single-quoted path keeps its backslashes.
        let (s, _) = parse("log_folder = 'C:\\Users\\me\\bavel'\n");
        assert_eq!(s.log_folder, "C:\\Users\\me\\bavel");
        let d = Settings::default();
        assert!(d.diagnostics);
        assert_eq!(d.log_folder, "");
    }

    #[test]
    fn env_expansion() {
        std::env::set_var("BAVEL_TEST_DIR", "C:\\x");
        assert_eq!(expand_env("%BAVEL_TEST_DIR%\\logs"), "C:\\x\\logs");
        assert_eq!(
            expand_env("%NO_SUCH_VAR_BAVEL%\\a"),
            "%NO_SUCH_VAR_BAVEL%\\a"
        );
        assert_eq!(expand_env("100%"), "100%");
        assert_eq!(expand_env("a%%b"), "a%%b");
    }

    #[test]
    fn empty_log_folder_is_the_data_folder() {
        let (dir, problem) = log_dir(&Settings::default());
        assert_eq!(dir, data_dir());
        assert!(problem.is_none());
    }

    #[test]
    fn computer_name_is_file_safe() {
        let n = computer_name();
        assert!(!n.is_empty());
        assert!(n
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
