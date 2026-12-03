//! Start with Windows: value `Bavel` under `HKCU\...\Run` (SPEC 6.3).

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

use bavel_win::util::wide;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const VALUE: &str = "Bavel";

/// The quoted path of this executable.
pub fn command() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    format!("\"{exe}\"")
}

pub fn get(value: &str) -> Option<String> {
    let key = wide(RUN_KEY);
    let name = wide(value);
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        )
    };
    if r.is_err() {
        return None;
    }
    let end = buf.iter().position(|&u| u == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// True when the Run value exists and points at this executable.
pub fn is_on() -> bool {
    get(VALUE)
        .map(|v| v.eq_ignore_ascii_case(&command()))
        .unwrap_or(false)
}

pub fn set(value: &str, on: bool) -> bool {
    let key = wide(RUN_KEY);
    let name = wide(value);
    unsafe {
        if on {
            let data = wide(&command());
            let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                REG_SZ.0,
                Some(bytes.as_ptr() as *const _),
                bytes.len() as u32,
            )
            .is_ok()
        } else {
            let r = RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
            );
            r.is_ok() || get(value).is_none()
        }
    }
}
