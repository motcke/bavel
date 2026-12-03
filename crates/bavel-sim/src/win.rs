//! Window helpers for the simulation.

use std::time::{Duration, Instant};

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::*;

use bavel_win::util::wide;

pub fn sleep_ms(ms: u64) {
    crate::guard::check();
    bavel_win::sleep(Duration::from_millis(ms));
}

pub fn wait<T>(timeout_ms: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if start.elapsed() > Duration::from_millis(timeout_ms) {
            return None;
        }
        sleep_ms(20);
    }
}

pub fn text_of(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 4096];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Visible top-level windows: (hwnd, class, title, pid).
pub fn top_windows() -> Vec<(HWND, String, String, u32)> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let v = &mut *(lp.0 as *mut Vec<HWND>);
        v.push(h);
        true.into()
    }
    let mut v: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v.into_iter()
        .filter(|&h| unsafe { IsWindowVisible(h).as_bool() })
        .map(|h| (h, bavel_win::util::class_name(h), text_of(h), pid_of(h)))
        .collect()
}

pub fn find_window(class: &str) -> Option<HWND> {
    let c = wide(class);
    unsafe { FindWindowW(PCWSTR(c.as_ptr()), PCWSTR::null()).ok() }.filter(|h| !h.is_invalid())
}

/// Bring a window to the foreground, using AttachThreadInput when Windows
/// refuses a plain SetForegroundWindow from a background process.
pub fn force_foreground(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        for attempt in 0..4 {
            let fg = GetForegroundWindow();
            if fg == hwnd {
                return true;
            }
            let fg_tid = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            let attached =
                fg_tid != 0 && fg_tid != me && AttachThreadInput(me, fg_tid, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            if attached {
                let _ = AttachThreadInput(me, fg_tid, false);
            }
            if wait(500, || (GetForegroundWindow() == hwnd).then_some(())).is_some() {
                return true;
            }
            if attempt == 1 {
                // A synthetic Alt tap makes this process eligible to set the foreground.
                bavel_win::input::send_vk_combo(&[], VK_MENU.0);
            }
        }
        GetForegroundWindow() == hwnd
    }
}

pub fn post(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> bool {
    unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wp), LPARAM(lp)).is_ok() }
}

pub fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}

// ------------------------------------------------------------ own target windows

/// A top-level window with one edit control (EDIT or RichEdit), on its own thread.
#[derive(Clone, Copy)]
pub struct EditWindow {
    pub top: HWND,
    pub edit: HWND,
}

unsafe impl Send for EditWindow {}

unsafe extern "system" fn target_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    match msg {
        WM_SETFOCUS => {
            let child = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
            if !child.is_invalid() {
                let _ = SetFocus(Some(child));
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_SIZE => {
            let child = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
            if !child.is_invalid() {
                let w = (lp.0 & 0xFFFF) as i32;
                let h = ((lp.0 >> 16) & 0xFFFF) as i32;
                let _ = MoveWindow(child, 0, 0, w, h, true);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_CLOSE => windows::Win32::Foundation::LRESULT(0), // closed only by the harness exiting
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Create the edit windows on a UI thread that keeps pumping messages.
pub fn spawn_edit_windows() -> (EditWindow, EditWindow) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = LoadLibraryW(PCWSTR(wide("Msftedit.dll").as_ptr()));
        let hinst = GetModuleHandleW(None).unwrap();
        let cls = wide("BavelSim.Target");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(target_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                (windows::Win32::Graphics::Gdi::COLOR_WINDOW.0 + 1) as usize as *mut _,
            ),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let make = |title: &str, class: &str, x: i32| -> EditWindow {
            let t = wide(title);
            let top = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(t.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                x,
                80,
                520,
                260,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap();
            let c = wide(class);
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(c.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE(0x0004 | 0x0040 | 0x1000), // ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
                0,
                0,
                500,
                220,
                Some(top),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap();
            SetWindowLongPtrW(top, GWLP_USERDATA, edit.0 as isize);
            let font = windows::Win32::Graphics::Gdi::GetStockObject(
                windows::Win32::Graphics::Gdi::DEFAULT_GUI_FONT,
            );
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            EditWindow { top, edit }
        };
        let a = make("Bavel Sim Edit", "EDIT", 40);
        let b = make("Bavel Sim RichEdit", "RICHEDIT50W", 600);
        tx.send((a, b)).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    rx.recv().unwrap()
}

impl EditWindow {
    pub fn set_text(&self, s: &str) {
        let w = wide(&s.replace("\r\n", "\n").replace('\n', "\r\n"));
        send(self.edit, WM_SETTEXT, 0, w.as_ptr() as isize);
    }

    pub fn text(&self) -> String {
        let n = send(self.edit, WM_GETTEXTLENGTH, 0, 0).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = send(self.edit, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize).max(0) as usize;
        String::from_utf16_lossy(&buf[..got])
    }

    /// Select UTF-16 positions `start..end` (equal = caret).
    pub fn select(&self, start: usize, end: usize) {
        send(self.edit, 0x00B1 /* EM_SETSEL */, start, end as isize);
    }
}
