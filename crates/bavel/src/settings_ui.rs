//! Settings window (SPEC 6.2): every key of the settings file in one window,
//! right to left, scaled for the monitor's DPI.
//!
//! State lives in a thread-local, like `app`. The window procedure borrows it
//! only briefly and never across a call that can send messages back to it.

use std::cell::RefCell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetMonitorInfoW,
    GetSysColor, GetSysColorBrush, MonitorFromPoint, RedrawWindow, SetBkColor, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, COLOR_WINDOW,
    COLOR_WINDOWTEXT, DEFAULT_CHARSET, FF_DONTCARE, FONT_WEIGHT, FW_NORMAL, HBRUSH, HDC, HFONT,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY, OUT_DEFAULT_PRECIS, PAINTSTRUCT, RDW_ALLCHILDREN,
    RDW_ERASE, RDW_INVALIDATE, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, BST_CHECKED, EM_SETLIMITTEXT, EM_SETSEL, ICC_LINK_CLASS,
    ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, NMHDR, NM_CLICK, NM_RETURN, WC_LINK,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{self, Settings};
use crate::{app, autostart, hotkey};
use bavel_win::layout_pair::{self, is_english, LayoutSetting};
use bavel_win::layouts;
use bavel_win::util::wide;

const CLASS: &str = "Bavel.Settings";

// Control ids. 1 and 2 are IDOK and IDCANCEL, which IsDialogMessage sends for
// Enter and Esc.
const ID_SAVE: usize = 1;
const ID_CANCEL: usize = 2;
const ID_LINK: usize = 30;

/// Layout in 96-DPI pixels: two columns of `COL_W`, the first on the right.
const COL_W: i32 = 460;
const WIDTH: i32 = 2 * COL_W;
const MARGIN: i32 = 28;
/// Where a field starts after its label, inside a column.
const FIELD_X: i32 = 180;
const FOOTER_H: i32 = 60;

const LOG_LABELS: [&str; 6] = [
    "כבוי",
    "שגיאות בלבד",
    "אזהרות ושגיאות",
    "רגיל",
    "מפורט",
    "מלא, כולל הטקסט שהומר",
];

const COPY_LABEL: &str = "המתנה להעתקה";
const SETTLE_LABEL: &str = "המתנה מזערית להדבקה";
const MAX_WAIT_LABEL: &str = "המתנה מרבית להדבקה";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Header,
    Text,
    Hint,
    Status,
    Other,
}

/// One child window and its rectangle at 96 DPI.
#[derive(Clone, Copy)]
struct Item {
    hwnd: HWND,
    kind: Kind,
    rect: (i32, i32, i32, i32),
}

struct Controls {
    enabled: HWND,
    autostart: HWND,
    hotkey: HWND,
    primary: HWND,
    secondary: HWND,
    switch_layout: HWND,
    restore: HWND,
    beep: HWND,
    copy: HWND,
    settle: HWND,
    max_wait: HWND,
    log: HWND,
    diagnostics: HWND,
    log_folder: HWND,
    status: HWND,
}

struct Win {
    hwnd: HWND,
    dpi: u32,
    body_font: HFONT,
    header_font: HFONT,
    footer_line: HBRUSH,
    /// The footer link sits on the footer colour, not the window colour.
    link: HWND,
    items: Vec<Item>,
    /// Client height at 96 DPI; the footer is its last `FOOTER_H` pixels.
    height: i32,
    c: Controls,
    /// The setting value behind each entry of the two layout lists.
    primary_values: Vec<String>,
    secondary_values: Vec<String>,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn with_win<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| match w.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

fn scale(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

fn make_font(px: i32, weight: FONT_WEIGHT, dpi: u32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale(px, dpi),
            0,
            0,
            0,
            weight.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            FF_DONTCARE.0 as u32,
            w!("Segoe UI"),
        )
    }
}

fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}

fn set_text(hwnd: HWND, text: &str) {
    let t = wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
    }
}

fn get_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut buf = vec![0u16; len + 1];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn is_checked(hwnd: HWND) -> bool {
    send(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

fn combo_add(hwnd: HWND, text: &str) {
    let t = wide(text);
    send(hwnd, CB_ADDSTRING, 0, t.as_ptr() as isize);
}

fn combo_index(hwnd: HWND) -> usize {
    send(hwnd, CB_GETCURSEL, 0, 0).max(0) as usize
}

/// Builds the children top to bottom and records where each one goes.
struct Builder {
    parent: HWND,
    /// Left edge of the current column.
    x0: i32,
    y: i32,
    items: Vec<Item>,
}

impl Builder {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        class: PCWSTR,
        text: &str,
        style: u32,
        ex: WINDOW_EX_STYLE,
        id: usize,
        kind: Kind,
        rect: (i32, i32, i32, i32),
    ) -> HWND {
        let t = wide(text);
        let rect = (self.x0 + rect.0, rect.1, rect.2, rect.3);
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                class,
                PCWSTR(t.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(self.parent),
                Some(HMENU(id as *mut _)),
                None,
                None,
            )
            .unwrap_or_default()
        };
        self.items.push(Item { hwnd, kind, rect });
        hwnd
    }

    fn header(&mut self, text: &str) {
        if self.y > 20 {
            self.y += 14;
        }
        self.add(
            w!("STATIC"),
            text,
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Header,
            (MARGIN, self.y, COL_W - 2 * MARGIN, 26),
        );
        self.y += 32;
    }

    fn check(&mut self, text: &str, on: bool) -> HWND {
        let h = self.add(
            w!("BUTTON"),
            text,
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Other,
            (MARGIN, self.y, COL_W - 2 * MARGIN, 24),
        );
        if on {
            send(h, BM_SETCHECK, BST_CHECKED.0 as usize, 0);
        }
        self.y += 30;
        h
    }

    fn label(&mut self, text: &str) {
        self.add(
            w!("STATIC"),
            text,
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Text,
            (MARGIN, self.y + 4, FIELD_X - MARGIN - 8, 22),
        );
    }

    fn combo(&mut self, label: &str, entries: &[String], selected: usize, w: i32) -> HWND {
        self.label(label);
        let h = self.add(
            w!("COMBOBOX"),
            "",
            CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | WS_TABSTOP.0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Other,
            (FIELD_X, self.y, w, 300),
        );
        for e in entries {
            combo_add(h, e);
        }
        send(h, CB_SETCURSEL, selected, 0);
        self.y += 36;
        h
    }

    fn number(&mut self, label: &str, value: u64) -> HWND {
        self.label(label);
        let h = self.add(
            w!("EDIT"),
            &value.to_string(),
            ES_NUMBER as u32 | ES_AUTOHSCROLL as u32 | WS_TABSTOP.0,
            WS_EX_CLIENTEDGE,
            0,
            Kind::Other,
            (FIELD_X, self.y, 76, 28),
        );
        send(h, EM_SETLIMITTEXT, 5, 0);
        self.add(
            w!("STATIC"),
            "אלפיות שנייה",
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Text,
            (FIELD_X + 86, self.y + 4, COL_W - MARGIN - FIELD_X - 86, 22),
        );
        self.y += 36;
        h
    }

    /// A label on its own line, a full-width text field under it, and a hint.
    /// The field reads left to right, for paths.
    fn path(&mut self, label: &str, value: &str, hint: &str) -> HWND {
        self.add(
            w!("STATIC"),
            label,
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Text,
            (MARGIN, self.y, COL_W - 2 * MARGIN, 22),
        );
        self.y += 26;
        let h = self.add(
            w!("EDIT"),
            value,
            ES_AUTOHSCROLL as u32 | WS_TABSTOP.0,
            WS_EX_CLIENTEDGE,
            0,
            Kind::Other,
            (MARGIN, self.y, COL_W - 2 * MARGIN, 28),
        );
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            SetWindowLongW(h, GWL_EXSTYLE, (ex & !WS_EX_LAYOUTRTL.0) as i32);
        }
        self.y += 32;
        self.add(
            w!("STATIC"),
            hint,
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Hint,
            (MARGIN, self.y, COL_W - 2 * MARGIN, 22),
        );
        self.y += 28;
        h
    }

    /// Continue in the second column, from the top.
    fn next_column(&mut self) -> i32 {
        let bottom = self.y;
        self.x0 = COL_W;
        self.y = 20;
        bottom
    }
}

/// Entries of a layout list: "automatic" first, then the installed layouts of
/// that kind. Returns the labels, the setting value behind each, and the entry
/// that matches `current`.
fn layout_entries(
    installed: &[u64],
    english: bool,
    current: &str,
) -> (Vec<String>, Vec<String>, usize) {
    let of_kind: Vec<u64> = installed
        .iter()
        .copied()
        .filter(|&h| is_english(h) == english)
        .collect();
    let name = |h: u64| {
        let lang = h as u32 & 0xFFFF;
        let same = installed
            .iter()
            .filter(|&&o| o as u32 & 0xFFFF == lang)
            .count();
        let n = layouts::display_name(h);
        if same > 1 {
            format!("{n} · {:08X}", h as u32)
        } else {
            n
        }
    };
    let auto = match of_kind.first() {
        Some(&h) => format!("אוטומטי: {}", name(h)),
        None => "אוטומטי (לא מותקנת)".to_string(),
    };
    let mut labels = vec![auto];
    let mut values = vec!["auto".to_string()];
    for &h in &of_kind {
        labels.push(name(h));
        values.push(format!("{:08X}", h as u32));
    }
    let selected = match LayoutSetting::parse(current) {
        Some(LayoutSetting::Hex(v)) => {
            match layout_pair::find_setting(&of_kind, v)
                .and_then(|h| of_kind.iter().position(|&o| o == h))
            {
                Some(i) => i + 1,
                None => {
                    // Keep a value that names a layout that is not installed now.
                    labels.push(format!("{current} (לא מותקנת)"));
                    values.push(current.to_string());
                    labels.len() - 1
                }
            }
        }
        _ => 0,
    };
    (labels, values, selected)
}

/// Open the window, or bring it to the front when it is already open.
pub fn open() {
    if let Some(h) = with_win(|w| w.hwnd) {
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let Some(settings) = app::current_settings() else {
        return;
    };
    if let Some(win) = create(&settings) {
        let hwnd = win.hwnd;
        let first = win.c.enabled;
        WIN.with(|w| *w.borrow_mut() = Some(win));
        relayout(true);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(first));
        }
    }
}

fn create(s: &Settings) -> Option<Win> {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_LINK_CLASS,
        };
        let _ = InitCommonControlsEx(&icc);
        let hinst = GetModuleHandleW(None).ok()?;
        let cls = wide(CLASS);
        let mut existing = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            ..Default::default()
        };
        // Register once: the window opens many times, and the icons below
        // belong to the class for the life of the process.
        if GetClassInfoExW(Some(hinst.into()), PCWSTR(cls.as_ptr()), &mut existing).is_err() {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc_),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: GetSysColorBrush(COLOR_WINDOW),
                hIcon: crate::tray::load_icon(crate::tray::ICON_APP, true),
                hIconSm: crate::tray::load_icon(crate::tray::ICON_APP, false),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }

        // Open on the monitor under the cursor; the size is set by relayout.
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let title = wide("Bavel: הגדרות");
        let hwnd = CreateWindowExW(
            WS_EX_LAYOUTRTL | WS_EX_CONTROLPARENT,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            pt.x,
            pt.y,
            100,
            100,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        let dpi = GetDpiForWindow(hwnd).max(96);

        let mut b = Builder {
            parent: hwnd,
            x0: 0,
            y: 20,
            items: Vec::new(),
        };

        b.header("כללי");
        let enabled = b.check("Bavel פעיל", s.enabled);
        let auto_on = b.check("הפעלה עם Windows", autostart::is_on());
        let keys: Vec<String> = hotkey::KEYS.iter().map(|k| k.1.to_string()).collect();
        let key_sel = hotkey::KEYS
            .iter()
            .position(|k| k.0 == s.hotkey_vk())
            .unwrap_or(0);
        let hotkey_box = b.combo("מקש ההמרה", &keys, key_sel, 130);

        b.header("שפות");
        let installed = layouts::installed();
        let (pl, pv, ps) = layout_entries(&installed, true, &s.primary_layout);
        let primary = b.combo("שפה אנגלית", &pl, ps, COL_W - MARGIN - FIELD_X);
        let (sl, sv, ss) = layout_entries(&installed, false, &s.secondary_layout);
        let secondary = b.combo("שפה שנייה", &sl, ss, COL_W - MARGIN - FIELD_X);
        let switch_layout = b.check(
            "החלפת שפת המקלדת לשפה שהטקסט הומר אליה",
            s.switch_layout_after_convert,
        );

        b.header("אחרי ההמרה");
        let restore = b.check("החזרת התוכן הקודם של הלוח", s.restore_clipboard);
        let beep = b.check("צפצוף בכל המרה", s.beep);

        let first_bottom = b.next_column();

        b.header("זמני המתנה");
        let copy = b.number(COPY_LABEL, s.copy_timeout_ms);
        let settle = b.number(SETTLE_LABEL, s.paste_settle_ms);
        let max_wait = b.number(MAX_WAIT_LABEL, s.paste_max_wait_ms);

        b.header("יומן ואבחון");
        let log_entries: Vec<String> = LOG_LABELS.iter().map(|s| s.to_string()).collect();
        let log_sel = config::LOG_LEVELS
            .iter()
            .position(|l| l.eq_ignore_ascii_case(&s.log_level))
            .unwrap_or(3);
        let log = b.combo("רמת פירוט ביומן", &log_entries, log_sel, 200);
        let diagnostics = b.check("קובץ אבחון: שורה לכל לחיצה, בלי הטקסט", s.diagnostics);
        let log_folder = b.path(
            "תיקיית היומנים",
            &s.log_folder,
            "ריק: התיקייה של קובץ ההגדרות. אפשר גם %OneDrive%\\Bavel.",
        );

        b.y = b.y.max(first_bottom);
        b.x0 = 0;

        let status = b.add(
            w!("STATIC"),
            "",
            0,
            WINDOW_EX_STYLE(0),
            0,
            Kind::Status,
            (MARGIN, b.y, WIDTH - 2 * MARGIN, 22),
        );
        b.y += 30;

        // Footer: the file link on the start side, the buttons on the end side.
        let footer = b.y;
        let btn_y = footer + (FOOTER_H - 32) / 2;
        let link = b.add(
            WC_LINK,
            "<a>פתיחת קובץ ההגדרות</a>",
            0x0001 | WS_TABSTOP.0, // LWS_TRANSPARENT
            WINDOW_EX_STYLE(0),
            ID_LINK,
            Kind::Other,
            (MARGIN, btn_y + 7, 170, 22),
        );
        b.add(
            w!("BUTTON"),
            "שמירה",
            BS_DEFPUSHBUTTON as u32 | WS_TABSTOP.0,
            WINDOW_EX_STYLE(0),
            ID_SAVE,
            Kind::Other,
            (WIDTH - MARGIN - 2 * 100 - 10, btn_y, 100, 32),
        );
        b.add(
            w!("BUTTON"),
            "ביטול",
            BS_PUSHBUTTON as u32 | WS_TABSTOP.0,
            WINDOW_EX_STYLE(0),
            ID_CANCEL,
            Kind::Other,
            (WIDTH - MARGIN - 100, btn_y, 100, 32),
        );

        Some(Win {
            hwnd,
            dpi,
            body_font: make_font(14, FW_NORMAL, dpi),
            header_font: make_font(17, FONT_WEIGHT(600), dpi),
            footer_line: CreateSolidBrush(rgb(223, 223, 223)),
            link,
            items: b.items,
            height: footer + FOOTER_H,
            c: Controls {
                enabled,
                autostart: auto_on,
                hotkey: hotkey_box,
                primary,
                secondary,
                switch_layout,
                restore,
                beep,
                copy,
                settle,
                max_wait,
                log,
                diagnostics,
                log_folder,
                status,
            },
            primary_values: pv,
            secondary_values: sv,
        })
    }
}

/// Place the children and size the window for the current DPI. `center`
/// centres it on the monitor it is on (first show only).
fn relayout(center: bool) {
    let Some((hwnd, dpi, height, places, body, header)) = with_win(|w| {
        (
            w.hwnd,
            w.dpi,
            w.height,
            w.items.clone(),
            w.body_font,
            w.header_font,
        )
    }) else {
        return;
    };
    unsafe {
        for Item {
            hwnd: h,
            kind,
            rect: (x, y, cw, ch),
        } in places
        {
            let font = if kind == Kind::Header { header } else { body };
            SendMessageW(
                h,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(0)),
            );
            let _ = SetWindowPos(
                h,
                None,
                scale(x, dpi),
                scale(y, dpi),
                scale(cw, dpi),
                scale(ch, dpi),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: scale(WIDTH, dpi),
            bottom: scale(height, dpi),
        };
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, ex, dpi);
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        if center {
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            let mon = MonitorFromPoint(
                POINT {
                    x: wr.left,
                    y: wr.top,
                },
                MONITOR_DEFAULTTOPRIMARY,
            );
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let work = mi.rcWork;
            let x = work.left + ((work.right - work.left) - ww).max(0) / 2;
            let y = work.top + ((work.bottom - work.top) - wh).max(0) / 2;
            let _ = SetWindowPos(hwnd, None, x, y, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                ww,
                wh,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
            );
        }
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}

fn paint(hdc: HDC, hwnd: HWND) {
    let Some((dpi, height, line)) = with_win(|w| (w.dpi, w.height, w.footer_line)) else {
        return;
    };
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let top = scale(height - FOOTER_H, dpi);
        let footer = RECT { top, ..rc };
        FillRect(hdc, &footer, GetSysColorBrush(COLOR_BTNFACE));
        let sep = RECT {
            top,
            bottom: top + scale(1, dpi).max(1),
            ..rc
        };
        FillRect(hdc, &sep, line);
    }
}

fn set_status(text: &str, focus: Option<HWND>) {
    let Some(status) = with_win(|w| w.c.status) else {
        return;
    };
    set_text(status, text);
    if let Some(f) = focus {
        unsafe {
            let _ = SetFocus(Some(f));
        }
        send(f, EM_SETSEL, 0, -1);
    }
}

/// Read the window into a settings value. On a bad number returns the message
/// and the field to focus.
fn read(base: &Settings) -> Result<(Settings, bool), (String, HWND)> {
    with_win(|w| {
        let mut s = base.clone();
        s.enabled = is_checked(w.c.enabled);
        s.hotkey = hotkey::KEYS[combo_index(w.c.hotkey).min(hotkey::KEYS.len() - 1)]
            .1
            .to_string();
        s.primary_layout =
            w.primary_values[combo_index(w.c.primary).min(w.primary_values.len() - 1)].clone();
        s.secondary_layout = w.secondary_values
            [combo_index(w.c.secondary).min(w.secondary_values.len() - 1)]
        .clone();
        s.switch_layout_after_convert = is_checked(w.c.switch_layout);
        s.restore_clipboard = is_checked(w.c.restore);
        s.beep = is_checked(w.c.beep);
        let numbers = [
            (w.c.copy, COPY_LABEL, config::COPY_TIMEOUT_RANGE),
            (w.c.settle, SETTLE_LABEL, config::PASTE_SETTLE_RANGE),
            (w.c.max_wait, MAX_WAIT_LABEL, config::PASTE_MAX_WAIT_RANGE),
        ];
        let mut got = [0u64; 3];
        for (i, (h, label, (lo, hi))) in numbers.into_iter().enumerate() {
            match get_text(h).trim().parse::<u64>() {
                Ok(v) if (lo..=hi).contains(&v) => got[i] = v,
                _ => return Err((format!("{label}: מספר בין {lo} ל-{hi}."), h)),
            }
        }
        s.copy_timeout_ms = got[0];
        s.paste_settle_ms = got[1];
        s.paste_max_wait_ms = got[2];
        s.log_level =
            config::LOG_LEVELS[combo_index(w.c.log).min(config::LOG_LEVELS.len() - 1)].to_string();
        s.diagnostics = is_checked(w.c.diagnostics);
        s.log_folder = get_text(w.c.log_folder).trim().to_string();
        if let (_, Some(_)) = config::log_dir(&s) {
            return Err((
                "לא ניתן ליצור את תיקיית היומנים או לכתוב בה.".to_string(),
                w.c.log_folder,
            ));
        }
        Ok((s, is_checked(w.c.autostart)))
    })
    .unwrap_or_else(|| Err((String::new(), HWND::default())))
}

fn save() {
    let Some(base) = app::current_settings() else {
        return;
    };
    let (new, autostart_on) = match read(&base) {
        Ok(v) => v,
        Err((msg, field)) => {
            set_status(&msg, Some(field));
            return;
        }
    };
    if new.hotkey != base.hotkey && !app::hotkey_free(new.hotkey_vk()) {
        let field = with_win(|w| w.c.hotkey);
        set_status(
            &format!("המקש {} תפוס על ידי תוכנה אחרת. בחר מקש אחר.", new.hotkey),
            None,
        );
        if let Some(f) = field {
            unsafe {
                let _ = SetFocus(Some(f));
            }
        }
        return;
    }
    if autostart_on != autostart::is_on() && !autostart::set(autostart::VALUE, autostart_on) {
        set_status("לא ניתן לשנות את ההפעלה עם Windows.", None);
        return;
    }
    if let Err(msg) = app::apply_settings(&new) {
        set_status(&msg, None);
        return;
    }
    close();
}

fn close() {
    if let Some(h) = with_win(|w| w.hwnd) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

fn open_file() {
    let path = config::config_path();
    let file = wide(&path.display().to_string());
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("notepad.exe"),
            PCWSTR(file.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Tab, Enter and Esc for the window. Called from the message loop before
/// dispatch; returns true when the message was handled.
pub fn pretranslate(msg: &MSG) -> bool {
    let Some(h) = with_win(|w| w.hwnd) else {
        return false;
    };
    unsafe {
        if msg.hwnd != h && !IsChild(h, msg.hwnd).as_bool() {
            return false;
        }
        IsDialogMessageW(h, msg).as_bool()
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wp.0 & 0xFFFF {
                ID_SAVE => save(),
                ID_CANCEL => close(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let h = &*(lp.0 as *const NMHDR);
            if h.idFrom == ID_LINK && (h.code == NM_CLICK || h.code == NM_RETURN) {
                open_file();
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wp.0 as *mut _);
            let child = HWND(lp.0 as *mut _);
            let kind = with_win(|w| {
                w.items
                    .iter()
                    .find(|i| i.hwnd == child)
                    .map(|i| i.kind)
                    .unwrap_or(Kind::Other)
            })
            .unwrap_or(Kind::Other);
            let color = match kind {
                Kind::Header => rgb(0, 95, 184),
                Kind::Status => rgb(196, 43, 28),
                Kind::Hint => rgb(96, 96, 96),
                Kind::Text | Kind::Other => COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
            };
            SetTextColor(hdc, color);
            if with_win(|w| w.link == child).unwrap_or(false) {
                SetBkMode(hdc, TRANSPARENT);
                return LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize);
            }
            SetBkColor(hdc, COLORREF(GetSysColor(COLOR_WINDOW)));
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        }
        WM_CTLCOLORBTN => LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hdc, hwnd);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_PRINTCLIENT => {
            let hdc = HDC(wp.0 as *mut _);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, GetSysColorBrush(COLOR_WINDOW));
            paint(hdc, hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wp.0 >> 16) as u32 & 0xFFFF;
            let suggested = *(lp.0 as *const RECT);
            let old = with_win(|w| {
                let old = (w.body_font, w.header_font);
                w.dpi = dpi;
                w.body_font = make_font(14, FW_NORMAL, dpi);
                w.header_font = make_font(17, FONT_WEIGHT(600), dpi);
                old
            });
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            relayout(false);
            if let Some((a, b)) = old {
                let _ = DeleteObject(a.into());
                let _ = DeleteObject(b.into());
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            close();
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // Children are gone by now, so the fonts can go too.
            let gone = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut g| g.take()));
            if let Some(w) = gone {
                let _ = DeleteObject(w.body_font.into());
                let _ = DeleteObject(w.header_font.into());
                let _ = DeleteObject(w.footer_line.into());
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
