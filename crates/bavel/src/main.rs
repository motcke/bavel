//! Bavel: press one key and text typed in the wrong keyboard layout is fixed.
//!
//! Usage:
//!   bavel              tray app
//!   bavel probe        tray app in UI Automation measurement mode (FR-9)
//!   bavel --dump-map   print the layout maps of the current pair (SPEC 4.1)
//!   bavel --uninstall  remove the Run value and the settings folder (SPEC 6.3)
//!   bavel --report [days]  summary of events.jsonl (D47)
//!   bavel --version

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod autostart;
mod config;
mod console;
mod diag;
mod dump;
mod hotkey;
mod logger;
mod probe_run;
mod settings_ui;
mod tray;
mod worker;

fn uninstall() -> i32 {
    console::attach();
    let run_ok = autostart::set(autostart::VALUE, false);
    let dir = config::data_dir();
    let dir_ok = !dir.exists() || std::fs::remove_dir_all(&dir).is_ok();
    console::print(&format!(
        "Run value: {}\nSettings folder {}: {}\n",
        if run_ok {
            "removed"
        } else {
            "could not be removed"
        },
        dir.display(),
        if dir_ok {
            "removed"
        } else {
            "could not be removed"
        }
    ));
    if run_ok && dir_ok {
        0
    } else {
        1
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(|s| s.as_str()) {
        None => app::run(false),
        Some("probe") => app::run(true),
        Some("--dump-map") => dump::run(),
        Some("--uninstall") => uninstall(),
        Some("--report") => {
            console::attach();
            let days = args.get(1).and_then(|d| d.parse().ok());
            // Read the folder the settings name (log_folder), with every computer's files.
            let settings = config::load_existing(&config::config_path()).unwrap_or_default();
            if let Some(p) = diag::setup(&settings) {
                console::print(&format!("{p}\n"));
            }
            console::print(&diag::report(days));
            0
        }
        Some("--version") => {
            console::attach();
            console::print(&format!("Bavel {}\n", env!("CARGO_PKG_VERSION")));
            0
        }
        Some(other) => {
            console::attach();
            console::print(&format!(
                "Unknown argument {other:?}.\nUsage: bavel [probe | --dump-map | --report [days] | --uninstall | --version]\n"
            ));
            2
        }
    };
    std::process::exit(code);
}
