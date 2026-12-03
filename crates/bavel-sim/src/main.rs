//! Desktop simulation tests for Bavel (SPEC 7.4).
//!
//! Starts `bavel.exe` with its own settings folder and F10 as the hotkey, drives
//! real windows with synthetic input, presses the hotkey and checks the text,
//! the clipboard and the keyboard layout afterwards. Writes a Markdown report.
//!
//! The desktop must be unlocked, and nobody should use the keyboard or mouse
//! while it runs.

#[cfg(windows)]
mod guard;
#[cfg(windows)]
mod sim;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    std::process::exit(sim::main());
    #[cfg(not(windows))]
    eprintln!("bavel-sim runs on Windows only");
}
