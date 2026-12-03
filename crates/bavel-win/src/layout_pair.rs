//! Choosing the primary and secondary layouts (FR-2.2 to FR-2.5, D25).
//!
//! Works on raw HKL values (`u64`, the low 32 bits are what matters) so it can be
//! unit-tested without Windows.

/// Primary language id of an HKL (low 10 bits of the LANGID in the low word).
pub fn primary_lang(hkl: u64) -> u16 {
    (hkl as u16) & 0x3FF
}

pub const LANG_ENGLISH: u16 = 0x09;
pub const LANG_HEBREW: u16 = 0x0D;

/// FR-2.2: English = primary language of the HKL's LANGID is `LANG_ENGLISH`.
pub fn is_english(hkl: u64) -> bool {
    primary_lang(hkl) == LANG_ENGLISH
}

/// A layout setting: `auto` or a hex value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutSetting {
    Auto,
    Hex(u32),
}

impl LayoutSetting {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("auto") {
            return Some(Self::Auto);
        }
        let s = s.trim_start_matches("0x").trim_start_matches("0X");
        if s.is_empty() || s.len() > 8 {
            return None;
        }
        u32::from_str_radix(s, 16).ok().map(Self::Hex)
    }
}

/// Find the installed HKL a hex setting names. An exact match of the low 32
/// bits wins (`F03D040D`); otherwise a value whose high word is 0 matches the
/// first installed layout with that LANGID (`0000040D`, `00000409`). Decision D36.
pub fn find_setting(installed: &[u64], v: u32) -> Option<u64> {
    if let Some(&h) = installed.iter().find(|&&h| h as u32 == v) {
        return Some(h);
    }
    if v >> 16 == 0 {
        return installed
            .iter()
            .copied()
            .find(|&h| (h as u32 & 0xFFFF) == v);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub primary: u64,
    pub secondary: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairError {
    NoEnglish,
    NoOther,
}

/// FR-2.3: choose the pair. A setting that names a layout that is not installed
/// (or not of the right kind) falls back to `auto`.
pub fn choose(
    installed: &[u64],
    primary: LayoutSetting,
    secondary: LayoutSetting,
) -> Result<Pair, PairError> {
    let first_english = installed.iter().copied().find(|&h| is_english(h));
    let first_other = installed.iter().copied().find(|&h| !is_english(h));
    let p = match primary {
        LayoutSetting::Hex(v) => find_setting(installed, v)
            .filter(|&h| is_english(h))
            .or(first_english),
        LayoutSetting::Auto => first_english,
    }
    .ok_or(PairError::NoEnglish)?;
    let s = match secondary {
        LayoutSetting::Hex(v) => find_setting(installed, v)
            .filter(|&h| !is_english(h))
            .or(first_other),
        LayoutSetting::Auto => first_other,
    }
    .ok_or(PairError::NoOther)?;
    Ok(Pair {
        primary: p,
        secondary: s,
    })
}

/// FR-2.4: a non-English active layout other than the configured secondary is
/// the secondary for this press.
pub fn secondary_for_press(pair: Pair, active: u64, installed: &[u64]) -> u64 {
    if !is_english(active) && installed.contains(&active) {
        active
    } else {
        pair.secondary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: u64 = 0x0409_0409;
    const UK: u64 = 0x0809_0809;
    const HE: u64 = 0xFFFF_FFFF_F03D_040D;
    const RU: u64 = 0x0419_0419;

    #[test]
    fn english_detection() {
        assert!(is_english(US));
        assert!(is_english(UK));
        assert!(!is_english(HE));
    }

    #[test]
    fn auto_pair() {
        assert_eq!(
            choose(&[US, HE], LayoutSetting::Auto, LayoutSetting::Auto),
            Ok(Pair {
                primary: US,
                secondary: HE
            })
        );
        assert_eq!(
            choose(&[HE, UK, US, RU], LayoutSetting::Auto, LayoutSetting::Auto),
            Ok(Pair {
                primary: UK,
                secondary: HE
            })
        );
    }

    #[test]
    fn settings_pick_layouts() {
        let p = choose(
            &[HE, UK, US, RU],
            LayoutSetting::Hex(0x0409),
            LayoutSetting::Hex(0x0419),
        )
        .unwrap();
        assert_eq!(
            p,
            Pair {
                primary: US,
                secondary: RU
            }
        );
        let p = choose(
            &[US, HE],
            LayoutSetting::Hex(0x0000_040D),
            LayoutSetting::Hex(0xF03D_040D),
        )
        .unwrap();
        assert_eq!(
            p,
            Pair {
                primary: US,
                secondary: HE
            },
            "a non-English primary setting falls back to auto"
        );
        let p = choose(&[US, HE], LayoutSetting::Hex(0x0809), LayoutSetting::Auto).unwrap();
        assert_eq!(p.primary, US, "missing layout falls back to auto");
    }

    #[test]
    fn missing_languages() {
        assert_eq!(
            choose(&[HE], LayoutSetting::Auto, LayoutSetting::Auto),
            Err(PairError::NoEnglish)
        );
        assert_eq!(
            choose(&[US, UK], LayoutSetting::Auto, LayoutSetting::Auto),
            Err(PairError::NoOther)
        );
    }

    #[test]
    fn per_press_secondary() {
        let pair = Pair {
            primary: US,
            secondary: HE,
        };
        assert_eq!(secondary_for_press(pair, RU, &[US, HE, RU]), RU);
        assert_eq!(secondary_for_press(pair, US, &[US, HE, RU]), HE);
    }

    #[test]
    fn parse_setting() {
        assert_eq!(LayoutSetting::parse("auto"), Some(LayoutSetting::Auto));
        assert_eq!(
            LayoutSetting::parse("0000040D"),
            Some(LayoutSetting::Hex(0x40D))
        );
        assert_eq!(
            LayoutSetting::parse("F03D040D"),
            Some(LayoutSetting::Hex(0xF03D040D))
        );
        assert_eq!(LayoutSetting::parse("xyz"), None);
    }
}
