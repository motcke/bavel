//! Hotkey names (FR-1.2, FR-1.6).

/// Allowed hotkeys: a single key with no modifiers (D2). Caps Lock and Print
/// Screen were dropped after the FR-1.4 check (D41).
pub const KEYS: &[(u16, &str)] = &[
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x73, "F4"),
    (0x74, "F5"),
    (0x75, "F6"),
    (0x76, "F7"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x79, "F10"),
    (0x7A, "F11"),
    (0x7B, "F12"),
    (0x2D, "Insert"),
    (0x13, "Pause"),
    (0x91, "ScrollLock"),
];

/// Name of an allowed key.
pub fn name(vk: u16) -> Option<&'static str> {
    KEYS.iter().find(|k| k.0 == vk).map(|k| k.1)
}

/// Parse a key name, ignoring case, spaces and underscores (`Caps Lock`, `caps_lock`).
pub fn parse(s: &str) -> Option<u16> {
    let norm: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    let norm = match norm.as_str() {
        "prtsc" | "prtscn" | "printscrn" => "printscreen".to_string(),
        "break" => "pause".to_string(),
        "ins" => "insert".to_string(),
        _ => norm,
    };
    KEYS.iter()
        .find(|k| k.1.to_ascii_lowercase() == norm)
        .map(|k| k.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for &(vk, n) in KEYS {
            assert_eq!(parse(n), Some(vk));
            assert_eq!(name(vk), Some(n));
        }
        assert_eq!(parse("scroll lock"), Some(0x91));
        assert_eq!(parse("caps lock"), None);
        assert_eq!(parse("f10"), Some(0x79));
        assert_eq!(parse("A"), None);
        assert_eq!(parse("Ctrl+F1"), None);
    }
}
