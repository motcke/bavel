//! Sending key combinations (SPEC 5.4) and waiting for modifiers (FR-1.7).

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_UP,
};

pub use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_A as KEY_A, VK_C as KEY_C, VK_END as KEY_END, VK_HOME as KEY_HOME, VK_LEFT as KEY_LEFT,
    VK_RETURN as KEY_RETURN, VK_RIGHT as KEY_RIGHT, VK_V as KEY_V,
};
pub use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL as MOD_CTRL, VK_SHIFT as MOD_SHIFT,
};

fn is_extended(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_HOME
            | VK_END
            | VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_INSERT
            | VK_DELETE
            | VK_PRIOR
            | VK_NEXT
            | VK_RCONTROL
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Press `mods` in order, tap `key`, release `mods` in reverse, all in one
/// `SendInput` call. Returns false if Windows did not take every event (for
/// example UIPI blocked it).
pub fn send_combo(mods: &[VIRTUAL_KEY], key: VIRTUAL_KEY) -> bool {
    let mut v = Vec::with_capacity(mods.len() * 2 + 2);
    for &m in mods {
        v.push(key_input(m, false));
    }
    v.push(key_input(key, false));
    v.push(key_input(key, true));
    for &m in mods.iter().rev() {
        v.push(key_input(m, true));
    }
    send(&v)
}

/// Press and release keys given as raw virtual-key codes: the first ones are
/// held while the last is tapped.
pub fn send_vk_combo(mods: &[u16], key: u16) -> bool {
    let mods: Vec<VIRTUAL_KEY> = mods.iter().map(|&m| VIRTUAL_KEY(m)).collect();
    send_combo(&mods, VIRTUAL_KEY(key))
}

fn send(v: &[INPUT]) -> bool {
    let n = unsafe { SendInput(v, std::mem::size_of::<INPUT>() as i32) };
    n as usize == v.len()
}

const MODIFIERS: [VIRTUAL_KEY; 8] = [
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
];

fn down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000) != 0
}

/// FR-1.7: wait until Ctrl, Alt, Shift and Win are released (poll every 5 ms,
/// up to `timeout`). If any is still down, send key-up for it. Returns true when
/// they were released by the user without help.
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    let ok = crate::poll_until(timeout, Duration::from_millis(5), || {
        !MODIFIERS.iter().any(|&m| down(m))
    });
    if !ok {
        let ups: Vec<INPUT> = MODIFIERS
            .iter()
            .filter(|&&m| down(m))
            .map(|&m| key_input(m, true))
            .collect();
        // Generic keys too, so the system's view of VK_SHIFT etc. is cleared.
        let generic: Vec<INPUT> = [VK_SHIFT, VK_CONTROL, VK_MENU]
            .iter()
            .map(|&m| key_input(m, true))
            .collect();
        send(&ups);
        send(&generic);
    }
    ok
}

/// Type text with `KEYEVENTF_UNICODE`, independent of the active layout. `\n`
/// is sent as Enter; `\r` is skipped.
pub fn type_text(s: &str) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_UNICODE, VK_RETURN};
    let mut ok = true;
    for ch in s.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            ok &= send_combo(&[], VK_RETURN);
            continue;
        }
        let mut buf = [0u16; 2];
        let mut v = Vec::new();
        for &u in ch.encode_utf16(&mut buf).iter() {
            for up in [false, true] {
                v.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: u,
                            dwFlags: KEYEVENTF_UNICODE
                                | if up {
                                    KEYEVENTF_KEYUP
                                } else {
                                    KEYBD_EVENT_FLAGS(0)
                                },
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
        ok &= send(&v);
    }
    ok
}

/// Press one key down or up, for tests that hold a modifier.
pub fn key_event(vk: u16, up: bool) -> bool {
    send(&[key_input(VIRTUAL_KEY(vk), up)])
}
