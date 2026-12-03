//! Clipboard backup, restore and private writes (SPEC 5.3 steps 4, 9, 12; FR-3.2; 7.2).
//!
//! All functions run on the thread that owns the [`Clipboard`] window.

use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, GetOpenClipboardWindow, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

use crate::util::wide;

pub const CF_UNICODETEXT: u32 = 13;

/// Formats that are GDI handles, not memory, and cannot be copied as bytes.
fn is_gdi_format(f: u32) -> bool {
    matches!(
        f,
        2      // CF_BITMAP (Windows synthesizes it from CF_DIB)
        | 3    // CF_METAFILEPICT (holds an HMETAFILE)
        | 9    // CF_PALETTE
        | 14   // CF_ENHMETAFILE
        | 0x80 // CF_OWNERDISPLAY
        | 0x82 // CF_DSPBITMAP
        | 0x83 // CF_DSPMETAFILEPICT
        | 0x8E // CF_DSPENHMETAFILE
    ) || (0x300..=0x3FF).contains(&f) // CF_GDIOBJFIRST..CF_GDIOBJLAST
}

#[derive(Debug)]
pub enum ClipError {
    /// Another program kept the clipboard open (7.2).
    Busy,
    Win(windows::core::Error),
}

impl std::fmt::Display for ClipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipError::Busy => write!(f, "clipboard busy"),
            ClipError::Win(e) => write!(f, "{e}"),
        }
    }
}

impl From<windows::core::Error> for ClipError {
    fn from(e: windows::core::Error) -> Self {
        ClipError::Win(e)
    }
}

/// Saved clipboard content: every memory format with its bytes, in enumeration order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backup {
    pub formats: Vec<(u32, Vec<u8>)>,
}

impl Backup {
    pub fn is_empty(&self) -> bool {
        self.formats.is_empty()
    }
}

/// The clipboard, opened through a hidden window owned by this thread.
pub struct Clipboard {
    hwnd: HWND,
    exclude_monitor: u32,
    can_history: u32,
    can_cloud: u32,
    viewer_ignore: u32,
}

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn register(name: &str) -> u32 {
    let w = wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(w.as_ptr())) }
}

fn alloc_bytes(bytes: &[u8]) -> windows::core::Result<HGLOBAL> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return Err(windows::core::Error::from_win32());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}

// Delayed rendering (D27, D40). The text waits here until a program asks for it.
thread_local! {
    static PENDING: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
    static RENDERED_AT: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    static READER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

const WM_RENDERFORMAT: u32 = 0x0305;
const WM_RENDERALLFORMATS: u32 = 0x0306;
const WM_DESTROYCLIPBOARD: u32 = 0x0307;

/// Put the pending text on the clipboard; called inside WM_RENDERFORMAT, where
/// the clipboard is already open by the program that asked.
unsafe fn render_pending() {
    if let Ok(reader) = GetOpenClipboardWindow() {
        let mut pid = 0u32;
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(reader, Some(&mut pid));
        let image = crate::util::process_image_path(pid).unwrap_or_default();
        log::debug!(
            "text requested by {} (class {}, pid {pid})",
            crate::util::file_name(&image),
            crate::util::class_name(reader)
        );
        let name = crate::util::file_name(&image).to_string();
        READER.with(|r| *r.borrow_mut() = name);
    } else {
        // Chrome and others open the clipboard without a window.
        log::debug!("text requested (the reader opened the clipboard without a window)");
        READER.with(|r| *r.borrow_mut() = "(no window)".to_string());
    }
    let bytes = PENDING.with(|p| p.borrow().clone());
    if let Some(bytes) = bytes {
        if let Ok(h) = alloc_bytes(&bytes) {
            if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))).is_err() {
                let _ = GlobalFree(Some(h));
            }
        }
        RENDERED_AT.with(|r| r.set(Some(Instant::now())));
    }
}

unsafe extern "system" fn clipboard_proc(
    hwnd: HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    match msg {
        WM_RENDERFORMAT => {
            if wp.0 as u32 == CF_UNICODETEXT {
                render_pending();
            }
            LRESULT(0)
        }
        WM_RENDERALLFORMATS => {
            // Bavel is exiting while it still owns unrendered text.
            if OpenClipboard(Some(hwnd)).is_ok() {
                if windows::Win32::System::DataExchange::GetClipboardOwner().ok() == Some(hwnd) {
                    render_pending();
                }
                let _ = CloseClipboard();
            }
            LRESULT(0)
        }
        WM_DESTROYCLIPBOARD => {
            PENDING.with(|p| *p.borrow_mut() = None);
            LRESULT(0)
        }
        _ => windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// The program that last asked for the delayed text, on this thread.
pub fn last_reader() -> String {
    READER.with(|r| r.borrow().clone())
}

/// When the delayed text was last rendered, on this thread.
pub fn rendered_at() -> Option<Instant> {
    RENDERED_AT.with(|r| r.get())
}

impl Clipboard {
    /// Like [`Clipboard::write_text_private`], but with delayed rendering: the
    /// clipboard holds a promise of `CF_UNICODETEXT`, and Windows asks this
    /// thread's window for the text (`WM_RENDERFORMAT`) at the moment a program
    /// reads it. [`rendered_at`] then tells exactly when the target pasted.
    /// The thread must keep pumping sent messages (see `crate::sleep`).
    ///
    /// `locale` (an LCID) goes into `CF_LOCALE`. Windows uses it to synthesize
    /// `CF_TEXT` for programs that ask for ANSI text; without it Windows takes
    /// the writing thread's input language, and Hebrew became `????` in Word (D46).
    pub fn write_text_delayed(&self, text: &str, locale: u32) -> Result<(), ClipError> {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.push(0);
        let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let _open = self.open()?;
        unsafe {
            EmptyClipboard()?;
            PENDING.with(|p| *p.borrow_mut() = Some(bytes));
            RENDERED_AT.with(|r| r.set(None));
            READER.with(|r| r.borrow_mut().clear());
            // A null handle means "render on request". It reports an error
            // because no handle is returned, so the result is not checked.
            let _ = SetClipboardData(CF_UNICODETEXT, None);
            let h = alloc_bytes(&locale.to_le_bytes())?;
            if SetClipboardData(16 /* CF_LOCALE */, Some(HANDLE(h.0))).is_err() {
                let _ = GlobalFree(Some(h));
            }
            let zero = 0u32.to_le_bytes();
            for f in [
                self.exclude_monitor,
                self.can_history,
                self.can_cloud,
                self.viewer_ignore,
            ] {
                if f == 0 {
                    continue;
                }
                let h = alloc_bytes(&zero)?;
                if SetClipboardData(f, Some(HANDLE(h.0))).is_err() {
                    let _ = GlobalFree(Some(h));
                }
            }
        }
        Ok(())
    }

    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            hwnd: crate::util::message_only_window_with("Bavel.Clipboard", clipboard_proc)?,
            exclude_monitor: register("ExcludeClipboardContentFromMonitorProcessing"),
            can_history: register("CanIncludeInClipboardHistory"),
            can_cloud: register("CanUploadToCloudClipboard"),
            // The older convention, honored by Ditto and other clipboard managers (D44).
            viewer_ignore: register("Clipboard Viewer Ignore"),
        })
    }

    /// Up to 10 attempts, 10 ms apart (7.2).
    fn open(&self) -> Result<Open, ClipError> {
        for i in 0..10 {
            if unsafe { OpenClipboard(Some(self.hwnd)) }.is_ok() {
                return Ok(Open);
            }
            if i < 9 {
                crate::sleep(Duration::from_millis(10));
            }
        }
        Err(ClipError::Busy)
    }

    /// Back up every memory format. Reading a delayed-rendered format makes its
    /// owner render it.
    pub fn backup(&self) -> Result<Backup, ClipError> {
        let _open = self.open()?;
        let mut formats = Vec::new();
        let mut f = 0u32;
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 {
                break;
            }
            if is_gdi_format(f) {
                continue;
            }
            unsafe {
                let Ok(h) = GetClipboardData(f) else { continue };
                let g = HGLOBAL(h.0);
                let size = GlobalSize(g);
                let p = GlobalLock(g) as *const u8;
                if p.is_null() {
                    continue;
                }
                let bytes = std::slice::from_raw_parts(p, size).to_vec();
                let _ = GlobalUnlock(g);
                formats.push((f, bytes));
            }
        }
        Ok(Backup { formats })
    }

    /// Put the backup back. An empty backup empties the clipboard.
    pub fn restore(&self, b: &Backup) -> Result<(), ClipError> {
        let _open = self.open()?;
        unsafe {
            EmptyClipboard()?;
            for (f, bytes) in &b.formats {
                let h = alloc_bytes(bytes)?;
                if SetClipboardData(*f, Some(HANDLE(h.0))).is_err() {
                    let _ = GlobalFree(Some(h));
                    log::warn!("restore: format {f} rejected");
                }
            }
        }
        Ok(())
    }

    /// Write `text` as `CF_UNICODETEXT`, marked so clipboard history, cloud
    /// clipboard and monitors skip it (5.3 step 9).
    pub fn write_text_private(&self, text: &str) -> Result<(), ClipError> {
        let _open = self.open()?;
        unsafe {
            EmptyClipboard()?;
            let mut units: Vec<u16> = text.encode_utf16().collect();
            units.push(0);
            let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
            let h = alloc_bytes(&bytes)?;
            if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))) {
                let _ = GlobalFree(Some(h));
                return Err(e.into());
            }
            let zero = 0u32.to_le_bytes();
            for f in [
                self.exclude_monitor,
                self.can_history,
                self.can_cloud,
                self.viewer_ignore,
            ] {
                if f == 0 {
                    continue;
                }
                let h = alloc_bytes(&zero)?;
                if SetClipboardData(f, Some(HANDLE(h.0))).is_err() {
                    let _ = GlobalFree(Some(h));
                }
            }
        }
        Ok(())
    }

    /// `CF_UNICODETEXT` content, if any.
    pub fn read_text(&self) -> Result<Option<String>, ClipError> {
        let _open = self.open()?;
        unsafe {
            let Ok(h) = GetClipboardData(CF_UNICODETEXT) else {
                return Ok(None);
            };
            let g = HGLOBAL(h.0);
            let size = GlobalSize(g) / 2;
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return Ok(None);
            }
            let units = std::slice::from_raw_parts(p, size);
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            let s = String::from_utf16_lossy(&units[..end]);
            let _ = GlobalUnlock(g);
            Ok(Some(s))
        }
    }
}

/// Clipboard sequence number.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// FR-3.2: wait until the sequence number differs from `from` (poll every 2 ms).
pub fn wait_sequence_change(from: u32, timeout: Duration) -> bool {
    crate::poll_until(timeout, Duration::from_millis(2), || sequence() != from)
}

/// Window that has the clipboard open, if any.
pub fn open_clipboard_window() -> Option<HWND> {
    unsafe { GetOpenClipboardWindow() }
        .ok()
        .filter(|h| !h.is_invalid())
}

/// 5.3 step 11: wait at least `settle`, then until no window has the clipboard
/// open, up to `max`. Returns the time waited.
pub fn wait_paste_done(settle: Duration, max: Duration) -> Duration {
    let start = Instant::now();
    crate::sleep(settle);
    while start.elapsed() < max {
        if open_clipboard_window().is_none() {
            break;
        }
        crate::sleep(Duration::from_millis(2));
    }
    start.elapsed()
}
