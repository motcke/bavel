//! Installed layouts, the active layout and building maps (FR-2, SPEC 4.1).

use bavel_core::{KeyChars, LayoutMap, HEBREW_P2S_OVERRIDES, SCAN_VKS};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, LOCALE_SLOCALIZEDDISPLAYNAME,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, MapVirtualKeyExW, ToUnicodeEx, HKL, MAPVK_VK_TO_VSC,
};

use crate::layout_pair::{primary_lang, LANG_HEBREW};

pub fn hkl_raw(h: HKL) -> u64 {
    h.0 as usize as u64
}

pub fn hkl_from_raw(v: u64) -> HKL {
    HKL(v as usize as *mut core::ffi::c_void)
}

/// FR-2.1: the installed layouts, in the order Windows lists them.
pub fn installed() -> Vec<u64> {
    unsafe {
        let n = GetKeyboardLayoutList(None);
        if n <= 0 {
            return Vec::new();
        }
        let mut v = vec![HKL::default(); n as usize];
        let got = GetKeyboardLayoutList(Some(&mut v));
        v.truncate(got.max(0) as usize);
        v.into_iter().map(hkl_raw).collect()
    }
}

/// Layout of a thread.
pub fn thread_layout(thread_id: u32) -> u64 {
    unsafe { hkl_raw(GetKeyboardLayout(thread_id)) }
}

/// What one key types in a layout, unshifted and with Shift (SPEC 4.1 steps 2, 3).
/// Uses flag 0x4 so the kernel keyboard state is left alone.
fn key_chars(vk: u16, hkl: HKL) -> KeyChars {
    let one = |shift: bool| -> Option<char> {
        let mut state = [0u8; 256];
        if shift {
            state[0x10] = 0x80;
        }
        let mut buf = [0u16; 8];
        unsafe {
            let scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(hkl));
            let r = ToUnicodeEx(vk as u32, scan, &state, &mut buf, 0x4, Some(hkl));
            if r < 0 {
                // Dead key: clear the dead-key state with one more call and skip it.
                let _ = ToUnicodeEx(vk as u32, scan, &state, &mut buf, 0x4, Some(hkl));
                return None;
            }
            if r != 1 {
                return None; // nothing, or a ligature of several units: not mappable 1:1
            }
            let c = char::from_u32(buf[0] as u32)?;
            if c.is_control() {
                return None;
            }
            Some(c)
        }
    };
    KeyChars::new(one(false), one(true))
}

/// Key table of one layout in [`SCAN_VKS`] order.
pub fn key_table(hkl: u64) -> Vec<KeyChars> {
    let h = hkl_from_raw(hkl);
    SCAN_VKS.iter().map(|&vk| key_chars(vk, h)).collect()
}

/// Build the map for a pair. The Hebrew override applies when the secondary is Hebrew.
pub fn build_map(primary: u64, secondary: u64) -> LayoutMap {
    let overrides: &[(char, char)] = if primary_lang(secondary) == LANG_HEBREW {
        HEBREW_P2S_OVERRIDES
    } else {
        &[]
    };
    LayoutMap::from_tables(&key_table(primary), &key_table(secondary), overrides)
}

/// Two-letter language tag for the tooltip, for example `EN`, `HE`.
pub fn lang_tag(hkl: u64) -> String {
    let langid = (hkl as u32) & 0xFFFF;
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(langid, Some(&mut buf), LOCALE_ALLOW_NEUTRAL_NAMES) };
    if n > 1 {
        let name = String::from_utf16_lossy(&buf[..(n - 1) as usize]);
        let lang = name.split('-').next().unwrap_or("").to_ascii_uppercase();
        if !lang.is_empty() {
            return lang;
        }
    }
    format!("{langid:04X}")
}

/// Language name in the Windows display language, for example `עברית (ישראל)`
/// or `English (United States)`. Falls back to the locale name.
pub fn display_name(hkl: u64) -> String {
    let locale = locale_name(hkl);
    let w: Vec<u16> = locale.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 128];
    let n = unsafe {
        GetLocaleInfoEx(
            windows::core::PCWSTR(w.as_ptr()),
            LOCALE_SLOCALIZEDDISPLAYNAME,
            Some(&mut buf),
        )
    };
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n - 1) as usize])
    } else {
        locale
    }
}

/// Full locale name (`en-US`, `he-IL`), for `--dump-map`.
pub fn locale_name(hkl: u64) -> String {
    let langid = (hkl as u32) & 0xFFFF;
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(langid, Some(&mut buf), LOCALE_ALLOW_NEUTRAL_NAMES) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n - 1) as usize])
    } else {
        format!("{langid:04X}")
    }
}
