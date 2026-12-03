//! Win32 building blocks for Bavel (SPEC 5.1, 5.2).
//!
//! Pure decision logic (pair choice, profile table, hotkey names) is kept in
//! functions that take plain values, so it is unit-tested without Windows state.

pub mod apps;
pub mod layout_pair;

#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod focus;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod layouts;
#[cfg(windows)]
pub mod probe;
#[cfg(windows)]
pub mod switch_layout;
#[cfg(windows)]
pub mod util;

/// Poll `cond` every `step` until it is true or `timeout` passes. Returns the last value.
/// Sleep that keeps answering sent messages on Windows (see `util::pump_sleep`).
pub fn sleep(d: std::time::Duration) {
    #[cfg(windows)]
    util::pump_sleep(d);
    #[cfg(not(windows))]
    std::thread::sleep(d);
}

pub fn poll_until(
    timeout: std::time::Duration,
    step: std::time::Duration,
    mut cond: impl FnMut() -> bool,
) -> bool {
    let start = std::time::Instant::now();
    loop {
        if cond() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        sleep(step);
    }
}
