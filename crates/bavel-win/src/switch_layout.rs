//! Switching the focused window's layout after converting (FR-6.2, D30).

use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_OEM_3, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_INPUTLANGCHANGEREQUEST};

use crate::input::send_combo;
use crate::layouts::thread_layout;
use crate::util::wide;

/// How the layout was switched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchMethod {
    AlreadyThere,
    FocusWindow,
    ForegroundWindow,
    Hotkey,
    Failed,
}

fn wait_for(thread_id: u32, target: u64) -> bool {
    crate::poll_until(Duration::from_millis(50), Duration::from_millis(5), || {
        thread_layout(thread_id) as u32 == target as u32
    })
}

fn post(hwnd: HWND, target: u64) -> bool {
    unsafe {
        PostMessageW(
            Some(hwnd),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(target as usize as isize),
        )
        .is_ok()
    }
}

/// The Windows "switch input language" hotkey from `HKCU\Keyboard Layout\Toggle`.
/// `1` Alt+Shift, `2` Ctrl+Shift, `4` grave accent; `3` (none) falls back to Win+Space.
fn toggle_hotkey() -> String {
    let key = wide("Keyboard Layout\\Toggle");
    for name in ["Language Hotkey", "Hotkey"] {
        let n = wide(name);
        let mut buf = [0u16; 8];
        let mut len = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(n.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut len),
            )
        };
        if r.is_ok() {
            let end = buf.iter().position(|&u| u == 0).unwrap_or(0);
            return String::from_utf16_lossy(&buf[..end]);
        }
    }
    "1".to_string() // Windows default
}

fn send_toggle() -> bool {
    match toggle_hotkey().as_str() {
        "2" => send_combo(&[VK_LCONTROL], VK_LSHIFT),
        "4" => send_combo(&[], VK_OEM_3),
        "3" => send_combo(&[VK_LWIN], VK_SPACE),
        _ => send_combo(&[VK_LMENU], VK_LSHIFT),
    }
}

/// Switch the layout of the window `focus` (thread `thread_id`) to `target`.
/// `layouts_installed` bounds how many times the toggle hotkey is tried.
pub fn switch(
    focus: HWND,
    foreground: HWND,
    thread_id: u32,
    target: u64,
    layouts_installed: usize,
) -> SwitchMethod {
    if thread_layout(thread_id) as u32 == target as u32 {
        return SwitchMethod::AlreadyThere;
    }
    if post(focus, target) && wait_for(thread_id, target) {
        return SwitchMethod::FocusWindow;
    }
    if foreground != focus && post(foreground, target) && wait_for(thread_id, target) {
        return SwitchMethod::ForegroundWindow;
    }
    for _ in 0..layouts_installed.saturating_sub(1).max(1) {
        send_toggle();
        if wait_for(thread_id, target) {
            return SwitchMethod::Hotkey;
        }
    }
    SwitchMethod::Failed
}
