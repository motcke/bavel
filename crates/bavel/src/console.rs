//! Output for the command-line modes of a GUI-subsystem exe.
//!
//! When started from `cmd` or PowerShell the exe has no console; it attaches to
//! the parent's. When the output is redirected (a pipe or file), the inherited
//! handle is used as is and the text is written as UTF-8.

use std::sync::OnceLock;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    AttachConsole, GetConsoleMode, GetStdHandle, WriteConsoleW, ATTACH_PARENT_PROCESS,
    CONSOLE_MODE, STD_OUTPUT_HANDLE,
};

use bavel_win::util::wide;

static OUT: OnceLock<usize> = OnceLock::new();

fn handle() -> HANDLE {
    HANDLE(*OUT.get_or_init(|| unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE).unwrap_or_default();
        if !h.is_invalid() && !h.0.is_null() {
            return h.0 as usize;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            let name = wide("CONOUT$");
            if let Ok(h) = CreateFileW(
                PCWSTR(name.as_ptr()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                return h.0 as usize;
            }
        }
        0
    }) as *mut _)
}

/// Find somewhere to print.
pub fn attach() {
    let _ = handle();
}

pub fn print(s: &str) {
    let h = handle();
    if h.0.is_null() {
        return;
    }
    unsafe {
        let mut mode = CONSOLE_MODE(0);
        if GetConsoleMode(h, &mut mode).is_ok() {
            let w: Vec<u16> = s.encode_utf16().collect();
            let _ = WriteConsoleW(h, &w, None, None);
        } else {
            let _ = WriteFile(h, Some(s.as_bytes()), None, None);
        }
    }
}
