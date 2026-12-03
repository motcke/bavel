//! Stop the simulation when a person uses the keyboard or mouse.
//!
//! The simulation sends keys such as Ctrl+A and Delete to whatever window is in
//! front. If someone is typing, their keys land in the test windows and the
//! test keys can land in their window. Low-level hooks see every event with an
//! "injected" flag, so physical input is easy to tell from the harness's own.
//! (Bavel itself uses no hooks, decision D3; this is a test tool only.)

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL,
    WH_MOUSE_LL,
};

static PHYSICAL: AtomicBool = AtomicBool::new(false);
static BAVEL_PID: AtomicU32 = AtomicU32::new(0);
// First physical mouse position seen; moves within a few pixels of it are
// sensor jitter, not a person.
static MOUSE_ORIGIN: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
const JITTER_PX: i32 = 25;
static WHAT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn note(s: String) {
    if let Ok(mut w) = WHAT.lock() {
        if w.is_empty() {
            *w = s;
        }
    }
}

unsafe extern "system" fn kb(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        // Scan code 0x21D is the fake left Ctrl that Windows itself sends when a
        // window switches to a layout with AltGr (Hebrew Standard has one).
        if k.flags.0 & LLKHF_INJECTED.0 == 0 && k.scanCode != 0x21D {
            note(format!(
                "key vk=0x{:02X} scan=0x{:02X} flags=0x{:X} msg=0x{:X}",
                k.vkCode, k.scanCode, k.flags.0, wp.0
            ));
            PHYSICAL.store(true, Ordering::SeqCst);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let jitter = wp.0 == 0x200 /* WM_MOUSEMOVE */ && {
            let mut o = MOUSE_ORIGIN.lock().unwrap();
            let (x0, y0) = *o.get_or_insert((m.pt.x, m.pt.y));
            (m.pt.x - x0).abs() <= JITTER_PX && (m.pt.y - y0).abs() <= JITTER_PX
        };
        if m.flags & LLMHF_INJECTED == 0 && !jitter {
            note(format!(
                "mouse msg=0x{:X} at ({}, {}) flags=0x{:X}",
                wp.0, m.pt.x, m.pt.y, m.flags
            ));
            PHYSICAL.store(true, Ordering::SeqCst);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Install the hooks on their own thread.
pub fn start() {
    std::thread::spawn(|| unsafe {
        let _k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb), None, 0);
        let _m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

pub fn set_bavel_pid(pid: u32) {
    BAVEL_PID.store(pid, Ordering::SeqCst);
}

/// Call before every synthetic key. Exits the process if a person used the
/// keyboard or mouse since the run started.
pub fn check() {
    if PHYSICAL.load(Ordering::SeqCst) {
        eprintln!("\nSTOPPED: someone used the keyboard or mouse. No more keys will be sent.");
        eprintln!(
            "first physical event: {}",
            WHAT.lock().map(|w| w.clone()).unwrap_or_default()
        );
        let pid = BAVEL_PID.load(Ordering::SeqCst);
        if pid != 0 {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .output();
        }
        std::process::exit(3);
    }
}
