//! The focused window, its thread, process and elevation (FR-2.6, FR-8.1, FR-8.2).

use windows::Win32::Foundation::HWND;
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

use crate::apps::{profile_for, Profile};
use crate::util::{class_name, file_name, process_image_path, OwnedHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    No,
    Yes,
    /// The token could not be read; treated as elevated (D31).
    Unknown,
}

#[derive(Clone, Debug)]
pub struct FocusInfo {
    /// Window with keyboard focus, or the foreground window when there is none.
    pub hwnd_focus: HWND,
    pub hwnd_fg: HWND,
    pub thread_id: u32,
    pub pid: u32,
    /// Image file name, for example `notepad.exe`.
    pub image: String,
    pub fg_class: String,
    pub focus_class: String,
    pub elevation: Elevation,
    pub profile: Profile,
}

// SAFETY: HWND is a plain handle value; we never dereference it.
unsafe impl Send for FocusInfo {}

impl FocusInfo {
    pub fn is_elevated(&self) -> bool {
        self.elevation != Elevation::No
    }
}

/// Elevation of a process. `Unknown` when it cannot be read.
pub fn process_elevation(pid: u32) -> Elevation {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return Elevation::Unknown;
        };
        let h = OwnedHandle(h);
        token_elevation(h.0)
    }
}

unsafe fn token_elevation(process: windows::Win32::Foundation::HANDLE) -> Elevation {
    let mut tok = Default::default();
    if OpenProcessToken(process, TOKEN_QUERY, &mut tok).is_err() {
        return Elevation::Unknown;
    }
    let tok = OwnedHandle(tok);
    let mut e = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    if GetTokenInformation(
        tok.0,
        TokenElevation,
        Some(&mut e as *mut _ as *mut core::ffi::c_void),
        std::mem::size_of::<TOKEN_ELEVATION>() as u32,
        &mut len,
    )
    .is_err()
    {
        return Elevation::Unknown;
    }
    if e.TokenIsElevated != 0 {
        Elevation::Yes
    } else {
        Elevation::No
    }
}

/// Whether Bavel itself runs elevated.
pub fn self_elevated() -> bool {
    unsafe { token_elevation(GetCurrentProcess()) == Elevation::Yes }
}

/// The focused window and everything Bavel needs to know about it. `None` when
/// no window has focus (the desktop).
pub fn current() -> Option<FocusInfo> {
    unsafe {
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let fg = GetForegroundWindow();
        let focus = if GetGUIThreadInfo(0, &mut gti).is_ok() && !gti.hwndFocus.is_invalid() {
            gti.hwndFocus
        } else {
            fg
        };
        if focus.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        let thread_id = GetWindowThreadProcessId(focus, Some(&mut pid));
        if thread_id == 0 {
            return None;
        }
        let image = process_image_path(pid)
            .map(|p| file_name(&p).to_string())
            .unwrap_or_default();
        let fg_class = class_name(fg);
        let focus_class = class_name(focus);
        let elevation = process_elevation(pid);
        let profile = profile_for(&image, &fg_class, &focus_class);
        Some(FocusInfo {
            hwnd_focus: focus,
            hwnd_fg: fg,
            thread_id,
            pid,
            image,
            fg_class,
            focus_class,
            elevation,
            profile,
        })
    }
}
