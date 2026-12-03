//! The tray application: main window, hotkey, menu, hotkey dialog (FR-1, FR-7, SPEC 6.2).
//!
//! All UI runs on the main thread. State lives in a thread-local `App`; window
//! procedures only borrow it briefly and never while a nested message loop runs
//! (menus, message boxes), so re-entrant messages cannot hit a held borrow.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT, VK_ESCAPE, VK_RETURN,
    VK_SNAPSHOT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{self, Settings};
use crate::tray::{IconState, Tray};
use crate::worker::{Engine, Outcome, Shared, Worker, WM_APP_DONE, WM_APP_JOB, WM_APP_QUIT_WORKER};
use crate::{autostart, hotkey};
use bavel_win::layouts;
use bavel_win::util::wide;

const HOTKEY_ID: i32 = 1;
const TRIAL_ID: i32 = 2;
const WM_APP_TRAY: u32 = WM_APP + 10;

const CMD_TOGGLE: usize = 100;
const CMD_HOTKEY: usize = 101;
const CMD_AUTOSTART: usize = 102;
const CMD_OPEN_SETTINGS: usize = 103;
const CMD_RELOAD: usize = 104;
const CMD_ABOUT: usize = 105;
const CMD_EXIT: usize = 106;
const CMD_SETTINGS: usize = 107;

const DLG_SAVE: usize = 1;
const DLG_CANCEL: usize = 2;

pub const MAIN_CLASS: &str = "Bavel.Main";
const DIALOG_CLASS: &str = "Bavel.HotkeyDialog";

struct Dialog {
    hwnd: HWND,
    key_label: HWND,
    status_label: HWND,
    captured: Option<u16>,
}

struct App {
    hwnd: HWND,
    shared: Arc<Mutex<Shared>>,
    worker: Worker,
    registered: Option<u16>,
    tray: Tray,
    taskbar_created: u32,
    dialog: Option<Dialog>,
    config_path: PathBuf,
    probe: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` with the app if it is not already borrowed (re-entrant message).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

/// A message box with the system warning icon, or else Bavel's own icon.
fn message_box(text: &str, warning: bool) {
    let t = wide(text);
    let c = wide("Bavel");
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let (style, icon) = if warning {
            (MB_ICONWARNING, PCWSTR::null())
        } else {
            (
                MB_USERICON,
                PCWSTR(std::ptr::without_provenance(crate::tray::ICON_APP as usize)),
            )
        };
        let params = MSGBOXPARAMSW {
            cbSize: std::mem::size_of::<MSGBOXPARAMSW>() as u32,
            hInstance: hinst.into(),
            lpszText: PCWSTR(t.as_ptr()),
            lpszCaption: PCWSTR(c.as_ptr()),
            dwStyle: MB_OK | style | MB_RTLREADING | MB_RIGHT | MB_SETFOREGROUND,
            lpszIcon: icon,
            ..Default::default()
        };
        MessageBoxIndirectW(&params);
    }
}

fn register(hwnd: HWND, id: i32, vk: u16) -> bool {
    unsafe { RegisterHotKey(Some(hwnd), id, HOT_KEY_MODIFIERS(MOD_NOREPEAT.0), vk as u32).is_ok() }
}

fn unregister(hwnd: HWND, id: i32) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), id);
    }
}

/// FR-1.6: trial registration with a temporary id.
fn key_available(hwnd: HWND, vk: u16) -> bool {
    let ok = register(hwnd, TRIAL_ID, vk);
    if ok {
        unregister(hwnd, TRIAL_ID);
    }
    ok
}

impl App {
    fn tooltip_and_state(&self) -> (String, IconState) {
        let s = self.shared.lock().unwrap();
        let key = s.settings.hotkey.clone();
        let prefix = if self.probe { "Bavel probe" } else { "Bavel" };
        match s.engine.pair {
            None => (
                format!("{prefix} · אין שפה אנגלית ושפה נוספת"),
                IconState::Warning,
            ),
            Some(p) => {
                let pair = format!(
                    "{} ⇄ {}",
                    layouts::lang_tag(p.primary),
                    layouts::lang_tag(p.secondary)
                );
                if self.registered.is_none() {
                    (
                        format!("{prefix} · המקש {key} לא רשום · {pair}"),
                        IconState::Warning,
                    )
                } else if s.settings.enabled {
                    (format!("{prefix} · {key} · {pair}"), IconState::Enabled)
                } else {
                    (
                        format!("{prefix} · כבוי · {key} · {pair}"),
                        IconState::Disabled,
                    )
                }
            }
        }
    }

    fn refresh_tray(&mut self) {
        let (tip, state) = self.tooltip_and_state();
        self.tray.set(state, &tip);
    }

    fn save_settings(&self) {
        let s = self.shared.lock().unwrap().settings.clone();
        if let Err(e) = config::save(&self.config_path, &s) {
            log::warn!("save settings: {e}");
        }
    }
}

/// Register the configured hotkey. Returns false on failure (FR-1.5).
fn register_configured(app: &mut App) -> bool {
    if let Some(_old) = app.registered.take() {
        unregister(app.hwnd, HOTKEY_ID);
    }
    let vk = app.shared.lock().unwrap().settings.hotkey_vk();
    if register(app.hwnd, HOTKEY_ID, vk) {
        app.registered = Some(vk);
        log::info!("hotkey {} registered", hotkey::name(vk).unwrap_or("?"));
        true
    } else {
        log::warn!(
            "hotkey {} could not be registered",
            hotkey::name(vk).unwrap_or("?")
        );
        crate::diag::event(
            "hotkey_failed",
            &[("hotkey", hotkey::name(vk).unwrap_or("?").to_string())],
        );
        false
    }
}

fn hotkey_failed_notice() {
    let key = with_app(|a| a.shared.lock().unwrap().settings.hotkey.clone()).unwrap_or_default();
    with_app(|a| {
        a.tray.notify(
            "Bavel",
            &format!("המקש {key} תפוס על ידי תוכנה אחרת. בחר מקש אחר."),
            true,
        );
        a.refresh_tray();
    });
    open_dialog();
}

// ---------------------------------------------------------------- menu

fn add_item(menu: HMENU, id: usize, text: &str, checked: bool) {
    let mut w = wide(text);
    let mii = MENUITEMINFOW {
        cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_ID | MIIM_STRING | MIIM_FTYPE | MIIM_STATE,
        fType: MFT_STRING | MFT_RIGHTORDER | MFT_RIGHTJUSTIFY,
        fState: if checked { MFS_CHECKED } else { MFS_UNCHECKED },
        wID: id as u32,
        dwTypeData: windows::core::PWSTR(w.as_mut_ptr()),
        cch: (w.len() - 1) as u32,
        ..Default::default()
    };
    unsafe {
        let n = GetMenuItemCount(Some(menu));
        let _ = InsertMenuItemW(menu, n.max(0) as u32, true, &mii);
    }
}

fn add_separator(menu: HMENU) {
    let mii = MENUITEMINFOW {
        cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE,
        fType: MFT_SEPARATOR | MFT_RIGHTORDER,
        ..Default::default()
    };
    unsafe {
        let n = GetMenuItemCount(Some(menu));
        let _ = InsertMenuItemW(menu, n.max(0) as u32, true, &mii);
    }
}

fn show_menu(hwnd: HWND) {
    let Some((enabled, key)) = with_app(|a| {
        let s = a.shared.lock().unwrap();
        (s.settings.enabled, s.settings.hotkey.clone())
    }) else {
        return;
    };
    let auto = autostart::is_on();
    let cmd = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        add_item(menu, CMD_SETTINGS, "הגדרות...", false);
        let _ = SetMenuDefaultItem(menu, CMD_SETTINGS as u32, 0);
        add_separator(menu);
        add_item(menu, CMD_TOGGLE, "פעיל", enabled);
        add_item(menu, CMD_HOTKEY, &format!("שינוי מקש ({key})..."), false);
        add_item(menu, CMD_AUTOSTART, "הפעלה עם Windows", auto);
        add_separator(menu);
        add_item(menu, CMD_OPEN_SETTINGS, "פתיחת קובץ ההגדרות", false);
        add_item(menu, CMD_RELOAD, "טעינת ההגדרות מחדש", false);
        add_item(menu, CMD_ABOUT, "אודות", false);
        add_separator(menu);
        add_item(menu, CMD_EXIT, "יציאה", false);
        let mut pt = Default::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let c = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LAYOUTRTL,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        c.0 as usize
    };
    run_command(cmd);
}

fn set_enabled(on: bool) {
    with_app(|a| {
        a.shared.lock().unwrap().settings.enabled = on;
        a.save_settings();
        a.refresh_tray();
        log::info!("enabled = {on}");
    });
}

fn reload() {
    let problems = with_app(|a| {
        let mut loaded = config::load(&a.config_path);
        let settings = loaded.settings;
        if let Some(p) = crate::diag::setup(&settings) {
            log::warn!("{p}");
            loaded.problems.push(p);
        }
        let engine = Engine::build(&settings);
        {
            let mut s = a.shared.lock().unwrap();
            s.settings = settings;
            s.engine = engine;
        }
        let ok = register_configured(a);
        a.refresh_tray();
        log::info!("settings reloaded");
        crate::diag::event("reload", &[("problems", loaded.problems.join("; "))]);
        (loaded.problems, ok)
    });
    if let Some((problems, ok)) = problems {
        if !problems.is_empty() {
            with_app(|a| a.tray.notify("Bavel: הגדרות", &problems.join("\n"), true));
        }
        if !ok {
            hotkey_failed_notice();
        }
    }
}

fn run_command(cmd: usize) {
    match cmd {
        CMD_TOGGLE => {
            let on = with_app(|a| a.shared.lock().unwrap().settings.enabled).unwrap_or(true);
            set_enabled(!on);
        }
        CMD_HOTKEY => open_dialog(),
        CMD_AUTOSTART => {
            let on = autostart::is_on();
            if !autostart::set(autostart::VALUE, !on) {
                message_box("לא ניתן לשנות את ההפעלה עם Windows.", true);
            }
        }
        CMD_OPEN_SETTINGS => {
            let path = with_app(|a| a.config_path.clone());
            if let Some(p) = path {
                let file = wide(&p.display().to_string());
                let exe = wide("notepad.exe");
                let verb = wide("open");
                unsafe {
                    ShellExecuteW(
                        None,
                        PCWSTR(verb.as_ptr()),
                        PCWSTR(exe.as_ptr()),
                        PCWSTR(file.as_ptr()),
                        None,
                        SW_SHOWNORMAL,
                    );
                }
            }
        }
        CMD_RELOAD => reload(),
        CMD_SETTINGS => crate::settings_ui::open(),
        CMD_ABOUT => {
            let text = format!(
                "Bavel {}\n\nתיקון טקסט שהוקלד בשפת מקלדת שגויה.\n\nהגדרות: {}",
                env!("CARGO_PKG_VERSION"),
                config::config_path().display()
            );
            message_box(&text, false);
        }
        CMD_EXIT => unsafe {
            if let Some(h) = with_app(|a| a.hwnd) {
                let _ = DestroyWindow(h);
            }
        },
        _ => {}
    }
}

// ---------------------------------------------------------------- settings window

/// The settings now in use.
pub(crate) fn current_settings() -> Option<Settings> {
    with_app(|a| a.shared.lock().unwrap().settings.clone())
}

/// True when `vk` is the registered hotkey or another program does not hold it.
pub(crate) fn hotkey_free(vk: u16) -> bool {
    with_app(|a| a.registered == Some(vk) || key_available(a.hwnd, vk)).unwrap_or(false)
}

/// Write settings from the settings window and apply them as "Reload settings" does.
pub(crate) fn apply_settings(new: &Settings) -> Result<(), String> {
    let path = with_app(|a| a.config_path.clone()).ok_or_else(String::new)?;
    config::save(&path, new).map_err(|e| format!("לא ניתן לשמור את ההגדרות: {e}"))?;
    log::info!("settings saved from the settings window");
    reload();
    Ok(())
}

// ---------------------------------------------------------------- hotkey dialog

fn open_dialog() {
    if let Some(Some(h)) = with_app(|a| a.dialog.as_ref().map(|d| d.hwnd)) {
        unsafe {
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    // Unregister the current hotkey while capturing, or pressing it here would convert.
    let current = with_app(|a| {
        if a.registered.take().is_some() {
            unregister(a.hwnd, HOTKEY_ID);
        }
        a.shared.lock().unwrap().settings.hotkey.clone()
    })
    .unwrap_or_default();
    let Some(dialog) = create_dialog(&current) else {
        return;
    };
    with_app(|a| {
        a.dialog = Some(dialog);
        a.refresh_tray();
    });
}

#[allow(clippy::too_many_arguments)]
fn child(
    parent: HWND,
    class: &str,
    text: &str,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
) -> HWND {
    let c = wide(class);
    let t = wide(text);
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(c.as_ptr()),
            PCWSTR(t.as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            Some(parent),
            Some(HMENU(id as *mut _)),
            None,
            None,
        )
        .unwrap_or_default();
        let font = GetStockObject(DEFAULT_GUI_FONT);
        SendMessageW(
            hwnd,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        hwnd
    }
}

fn create_dialog(current: &str) -> Option<Dialog> {
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let cls = wide(DIALOG_CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(dialog_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                (windows::Win32::Graphics::Gdi::COLOR_BTNFACE.0 + 1) as usize as *mut _,
            ),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let (w, h) = (380, 190);
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let title = wide("Bavel: מקש קיצור");
        let hwnd = CreateWindowExW(
            WS_EX_LAYOUTRTL | WS_EX_DLGMODALFRAME | WS_EX_TOPMOST,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_CAPTION | WS_SYSMENU | WS_POPUP,
            (sx - w) / 2,
            (sy - h) / 2,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        child(
            hwnd,
            "STATIC",
            "לחץ על המקש החדש: F1 עד F12, Insert, Pause או ScrollLock.",
            WINDOW_STYLE(0),
            16,
            12,
            340,
            36,
            0,
        );
        let key_label = child(
            hwnd,
            "STATIC",
            &format!("מקש: {current}"),
            WINDOW_STYLE(0x1),
            16,
            56,
            340,
            22,
            0,
        );
        let status_label = child(hwnd, "STATIC", "", WINDOW_STYLE(0), 16, 82, 340, 22, 0);
        child(
            hwnd,
            "BUTTON",
            "שמירה",
            WINDOW_STYLE(BS_DEFPUSHBUTTON as u32) | WS_TABSTOP,
            16,
            112,
            100,
            28,
            DLG_SAVE,
        );
        child(
            hwnd,
            "BUTTON",
            "ביטול",
            WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
            126,
            112,
            100,
            28,
            DLG_CANCEL,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        Some(Dialog {
            hwnd,
            key_label,
            status_label,
            captured: None,
        })
    }
}

fn set_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

/// Close the dialog. `save` registers the captured key; on failure the dialog
/// stays open with a message and the old key is kept.
fn close_dialog(save: bool) {
    let Some((main, dlg, captured, status)) = with_app(|a| {
        a.dialog
            .as_ref()
            .map(|d| (a.hwnd, d.hwnd, d.captured, d.status_label))
    })
    .flatten() else {
        return;
    };
    if save {
        if let Some(vk) = captured {
            if !register(main, HOTKEY_ID, vk) {
                set_text(status, "המקש תפוס על ידי תוכנה אחרת. בחר מקש אחר.");
                log::warn!(
                    "hotkey dialog: {} is taken",
                    hotkey::name(vk).unwrap_or("?")
                );
                return;
            }
            let name = hotkey::name(vk).unwrap_or("F1").to_string();
            with_app(|a| {
                a.registered = Some(vk);
                a.shared.lock().unwrap().settings.hotkey = name.clone();
                a.save_settings();
            });
            log::info!("hotkey changed to {name}");
            crate::diag::event("hotkey_changed", &[("hotkey", name.clone())]);
        }
    }
    with_app(|a| a.dialog = None);
    unsafe {
        let _ = DestroyWindow(dlg);
    }
    // Cancel, or Save with nothing captured: put the previous key back.
    let need = with_app(|a| a.registered.is_none()).unwrap_or(false);
    if need {
        let ok = with_app(register_configured).unwrap_or(false);
        if !ok {
            with_app(|a| {
                a.tray
                    .notify("Bavel", "המקש לא נרשם. בחר מקש אחר מהתפריט.", true)
            });
        }
    }
    with_app(|a| a.refresh_tray());
}

/// Key capture for the dialog, called from the message loop before dispatch.
/// Returns true when the message was consumed.
fn dialog_pretranslate(msg: &MSG) -> bool {
    let Some(Some((dlg, key_label, status, main))) = with_app(|a| {
        a.dialog
            .as_ref()
            .map(|d| (d.hwnd, d.key_label, d.status_label, a.hwnd))
    }) else {
        return false;
    };
    let ours = msg.hwnd == dlg || unsafe { IsChild(dlg, msg.hwnd).as_bool() };
    if !ours {
        return false;
    }
    let is_down = msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN;
    let is_up = msg.message == WM_KEYUP || msg.message == WM_SYSKEYUP;
    if !is_down && !is_up {
        return false;
    }
    let vk = msg.wParam.0 as u16;
    if let Some(name) = hotkey::name(vk) {
        // Print Screen arrives only as a key-up.
        if is_down || vk == VK_SNAPSHOT.0 {
            let available = key_available(main, vk);
            set_text(key_label, &format!("מקש: {name}"));
            set_text(
                status,
                if available {
                    ""
                } else {
                    "המקש תפוס על ידי תוכנה אחרת."
                },
            );
            with_app(|a| {
                if let Some(d) = a.dialog.as_mut() {
                    d.captured = if available { Some(vk) } else { None };
                }
            });
        }
        return true; // also swallow the key-up, so F10 does not open a menu
    }
    if is_down && vk == VK_ESCAPE.0 {
        close_dialog(false);
        return true;
    }
    if is_down
        && ![
            VK_TAB.0,
            VK_RETURN.0,
            VK_SPACE.0,
            0x10,
            0x11,
            0x12,
            0x5B,
            0x5C,
        ]
        .contains(&vk)
    {
        set_text(status, "מקש לא נתמך.");
        return true;
    }
    false
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wp.0 & 0xFFFF {
                DLG_SAVE => close_dialog(true),
                DLG_CANCEL => close_dialog(false),
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            close_dialog(false);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---------------------------------------------------------------- main window

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wp.0 as i32 == HOTKEY_ID => {
            let go = with_app(|a| {
                let enabled = a.probe || a.shared.lock().unwrap().settings.enabled;
                if !enabled {
                    log::debug!("press ignored: disabled");
                    return None;
                }
                if a.worker.busy.swap(true, Ordering::SeqCst) {
                    log::info!("press ignored: busy");
                    return None;
                }
                Some(a.worker.thread_id)
            })
            .flatten();
            if let Some(tid) = go {
                let _ = PostThreadMessageW(tid, WM_APP_JOB, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        // Menu commands by id. The tray menu uses TPM_RETURNCMD; this path lets
        // the simulation tests drive the same commands with PostMessage.
        WM_COMMAND if lp.0 == 0 => {
            run_command(wp.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_APP_DONE => {
            if wp.0 == Outcome::Converted as usize {
                log::trace!("done");
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            match (lp.0 as u32) & 0xFFFF {
                // Either button opens the menu (FR-7.1).
                WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            with_app(|a| {
                a.tray.remove();
                let _ = PostThreadMessageW(
                    a.worker.thread_id,
                    WM_APP_QUIT_WORKER,
                    WPARAM(0),
                    LPARAM(0),
                );
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let tb = with_app(|a| a.taskbar_created).unwrap_or(0);
            if tb != 0 && msg == tb {
                with_app(|a| {
                    a.tray.add();
                    a.refresh_tray();
                });
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn create_main_window() -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let cls = wide(MAIN_CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(main_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        // A hidden top-level window rather than a message-only one: it receives the
        // TaskbarCreated broadcast and can own the tray menu (decision D35).
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(cls.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()
    }
}

/// FR-7.3. Returns false when another instance holds the mutex.
fn single_instance() -> bool {
    let name = wide("Local\\Bavel.SingleInstance");
    unsafe {
        let h = CreateMutexW(None, true, PCWSTR(name.as_ptr()));
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        // The handle stays open for the life of the process on purpose.
        if let Ok(h) = h {
            let _ = h;
        }
        !already
    }
}

pub fn run(probe: bool) -> i32 {
    if !single_instance() {
        message_box("Bavel כבר פועל. הסמל שלו נמצא באזור ההודעות.", false);
        return 1;
    }
    let config_path = config::config_path();
    let mut loaded = config::load(&config_path);
    if let Some(p) = crate::diag::setup(&loaded.settings) {
        log::warn!("{p}");
        loaded.problems.push(p);
    }
    log::info!(
        "Bavel {} starting{} (config {})",
        env!("CARGO_PKG_VERSION"),
        if probe { " in probe mode" } else { "" },
        config_path.display()
    );

    let Some(hwnd) = create_main_window() else {
        log::error!("main window could not be created");
        return 2;
    };
    let engine = Engine::build(&loaded.settings);
    if let Some(p) = engine.pair {
        log::info!(
            "pair {:08X} / {:08X}, {} layouts installed",
            p.primary as u32,
            p.secondary as u32,
            engine.installed.len()
        );
    } else {
        log::warn!("no valid layout pair among {:X?}", engine.installed);
    }
    crate::diag::event(
        "start",
        &[
            ("version", env!("CARGO_PKG_VERSION").to_string()),
            ("mode", if probe { "probe" } else { "normal" }.to_string()),
            ("hotkey", loaded.settings.hotkey.clone()),
            (
                "layouts",
                engine
                    .installed
                    .iter()
                    .map(|h| format!("{:08X}", *h as u32))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            (
                "pair",
                engine
                    .pair
                    .map(|p| format!("{:08X}/{:08X}", p.primary as u32, p.secondary as u32))
                    .unwrap_or_else(|| "none".into()),
            ),
            ("problems", loaded.problems.join("; ")),
            ("first_run", loaded.created.to_string()),
        ],
    );
    let shared = Arc::new(Mutex::new(Shared {
        settings: loaded.settings.clone(),
        engine,
        probe_mode: probe,
    }));
    let worker = Worker::spawn(shared.clone(), hwnd);
    let taskbar_created = unsafe {
        let n = wide("TaskbarCreated");
        RegisterWindowMessageW(PCWSTR(n.as_ptr()))
    };
    let tray = Tray::new(hwnd, WM_APP_TRAY);
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            hwnd,
            shared,
            worker,
            registered: None,
            tray,
            taskbar_created,
            dialog: None,
            config_path,
            probe,
        })
    });
    let registered = with_app(|a| {
        let ok = register_configured(a);
        let (tip, state) = a.tooltip_and_state();
        a.tray.set(state, &tip);
        a.tray.add();
        ok
    })
    .unwrap_or(false);

    if loaded.created {
        // First run (6.3): explain the hotkey; start with Windows on.
        if !config::is_test_home() {
            autostart::set(autostart::VALUE, true);
        }
        let key = loaded.settings.hotkey.clone();
        with_app(|a| {
            a.tray.notify(
                "Bavel פועל",
                &format!("סמן טקסט שהוקלד בשפה הלא נכונה ולחץ {key}. בלי סימון, השורה כולה מומרת."),
                false,
            )
        });
    }
    if !loaded.problems.is_empty() {
        with_app(|a| {
            a.tray
                .notify("Bavel: הגדרות", &loaded.problems.join("\n"), true)
        });
    }
    if with_app(|a| a.shared.lock().unwrap().engine.pair.is_none()).unwrap_or(false) {
        with_app(|a| {
            a.tray.notify(
                "Bavel",
                "צריך שפת מקלדת אנגלית ועוד שפה אחת. המקש לא יעשה דבר.",
                true,
            )
        });
    }
    if !registered {
        hotkey_failed_notice();
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if dialog_pretranslate(&msg) || crate::settings_ui::pretranslate(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    log::info!("Bavel exiting");
    crate::diag::event("exit", &[]);
    APP.with(|a| a.borrow_mut().take());
    0
}

#[allow(dead_code)]
fn _unused(_: RECT, _: Settings) {}
