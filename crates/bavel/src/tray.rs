//! Tray icon, tooltip and notifications (FR-7.1, FR-7.2, FR-2.5).

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{LoadIconMetric, LIM_LARGE, LIM_SMALL};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
    NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconState {
    Enabled,
    Disabled,
    Warning,
}

pub struct Tray {
    hwnd: HWND,
    callback: u32,
    icons: [HICON; 3],
    state: IconState,
    tip: String,
}

const ID: u32 = 1;

/// Icon resource ids in `res/bavel.rc`.
pub const ICON_APP: u16 = 1;
const ICON_OFF: u16 = 2;
const ICON_WARN: u16 = 3;

/// Load an icon from the exe's resources at the system size for the current
/// DPI: small for the tray and title bars, large for Alt+Tab. The caller owns
/// the handle and frees it with `DestroyIcon`.
pub fn load_icon(id: u16, large: bool) -> HICON {
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return HICON::default();
        };
        let size = if large { LIM_LARGE } else { LIM_SMALL };
        LoadIconMetric(
            Some(hinst.into()),
            PCWSTR(std::ptr::without_provenance(id as usize)),
            size,
        )
        .unwrap_or_default()
    }
}

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

impl Tray {
    pub fn new(hwnd: HWND, callback: u32) -> Self {
        let icons = [
            load_icon(ICON_APP, false),
            load_icon(ICON_OFF, false),
            load_icon(ICON_WARN, false),
        ];
        Self {
            hwnd,
            callback,
            icons,
            state: IconState::Enabled,
            tip: String::new(),
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            ..Default::default()
        }
    }

    fn icon(&self) -> HICON {
        self.icons[self.state as usize]
    }

    /// Add the icon; also used after Explorer restarts (`TaskbarCreated`).
    pub fn add(&self) -> bool {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = self.callback;
        d.hIcon = self.icon();
        copy_into(&mut d.szTip, &self.tip);
        unsafe { Shell_NotifyIconW(NIM_ADD, &d).as_bool() }
    }

    pub fn set(&mut self, state: IconState, tip: &str) {
        self.state = state;
        self.tip = tip.to_string();
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        d.hIcon = self.icon();
        copy_into(&mut d.szTip, tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    /// Balloon / toast notification.
    pub fn notify(&self, title: &str, text: &str, warning: bool) {
        log::info!("notification: {title}: {text}");
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        copy_into(&mut d.szInfoTitle, title);
        copy_into(&mut d.szInfo, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    pub fn remove(&self) {
        let d = self.data();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        for i in self.icons {
            unsafe {
                let _ = DestroyIcon(i);
            }
        }
    }
}
