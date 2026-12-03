//! Bavel conversion engine.
//!
//! No Win32 here: everything in this crate runs and is tested on any OS.
//! The Windows side (`bavel-win`) reads the installed layouts into
//! [`KeyChars`] tables and hands them to [`LayoutMap::from_tables`].
//!
//! Spec references: SPEC.md section 4.1 (building the maps) and FR-5 (conversion).

use std::collections::{HashMap, HashSet};

pub mod reference;

/// Virtual-key codes scanned to build a map, in scan order (SPEC 4.1 step 1).
///
/// `VK_0`..`VK_9`, `VK_A`..`VK_Z`, `VK_SPACE`, `VK_OEM_1`..`VK_OEM_8`,
/// `VK_OEM_102`, `VK_OEM_PLUS`, `VK_OEM_COMMA`, `VK_OEM_MINUS`, `VK_OEM_PERIOD`.
pub const SCAN_VKS: [u16; 50] = [
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, // 0-9
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, // A-Z
    0x20, // space
    0xBA, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, // OEM_1..OEM_8
    0xE2, // OEM_102
    0xBB, 0xBC, 0xBD, 0xBE, // OEM_PLUS, OEM_COMMA, OEM_MINUS, OEM_PERIOD
];

/// The Hebrew override (SPEC 4.1 step 6): Word turns a
/// typed `'` into `’` (U+2019); converting English to Hebrew maps it to `,`,
/// which is what the `'` key types in Hebrew.
pub const HEBREW_P2S_OVERRIDES: &[(char, char)] = &[('\u{2019}', ',')];

/// What one physical key types in one layout, without and with Shift.
/// `None` means the key types nothing (or is a dead key).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct KeyChars {
    pub unshifted: Option<char>,
    pub shifted: Option<char>,
}

impl KeyChars {
    pub const fn new(unshifted: Option<char>, shifted: Option<char>) -> Self {
        Self { unshifted, shifted }
    }

    fn level(&self, shifted: bool) -> Option<char> {
        if shifted {
            self.shifted
        } else {
            self.unshifted
        }
    }
}

/// Direction of conversion for one character (FR-5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// English (primary) to the other language.
    PrimaryToSecondary,
    /// The other language to English.
    SecondaryToPrimary,
}

impl Direction {
    fn other(self) -> Self {
        match self {
            Direction::PrimaryToSecondary => Direction::SecondaryToPrimary,
            Direction::SecondaryToPrimary => Direction::PrimaryToSecondary,
        }
    }
}

/// Character maps for one pair of layouts (SPEC 4.1).
#[derive(Clone, Debug, Default)]
pub struct LayoutMap {
    p2s: HashMap<char, char>,
    s2p: HashMap<char, char>,
    primary_letters: HashSet<char>,
    secondary_letters: HashSet<char>,
}

impl LayoutMap {
    /// Build the maps from two key tables of equal length, index `i` being the
    /// same physical key in both (SPEC 4.1 steps 4 to 7).
    ///
    /// Rules:
    /// - A character that one key types in both layouts at the same Shift level
    ///   is "the same in both layouts" and is left out of both maps (4.2).
    /// - When one character comes from two keys, the first wins. All unshifted
    ///   positions are scanned before all shifted ones, so an unshifted key always
    ///   beats a shifted one.
    /// - Latin uppercase letters are not keys of the primary-to-secondary map;
    ///   FR-5.4 handles them.
    /// - `p2s_overrides` are inserted last and win.
    pub fn from_tables(
        primary: &[KeyChars],
        secondary: &[KeyChars],
        p2s_overrides: &[(char, char)],
    ) -> Self {
        assert_eq!(
            primary.len(),
            secondary.len(),
            "key tables must describe the same keys"
        );

        let mut map = LayoutMap::default();

        for k in primary {
            for c in [k.unshifted, k.shifted].into_iter().flatten() {
                if c.is_alphabetic() {
                    map.primary_letters.insert(c);
                }
            }
        }
        for k in secondary {
            for c in [k.unshifted, k.shifted].into_iter().flatten() {
                if c.is_alphabetic() && !map.primary_letters.contains(&c) {
                    map.secondary_letters.insert(c);
                }
            }
        }

        let mut same: HashSet<char> = HashSet::new();
        for shifted in [false, true] {
            for (p, s) in primary.iter().zip(secondary) {
                if let (Some(pc), Some(sc)) = (p.level(shifted), s.level(shifted)) {
                    if pc == sc {
                        same.insert(pc);
                    }
                }
            }
        }

        for shifted in [false, true] {
            for (p, s) in primary.iter().zip(secondary) {
                let (Some(pc), Some(sc)) = (p.level(shifted), s.level(shifted)) else {
                    continue;
                };
                if pc == sc {
                    continue;
                }
                let latin_upper = pc.is_uppercase() && map.primary_letters.contains(&pc);
                if !latin_upper && !same.contains(&pc) {
                    map.p2s.entry(pc).or_insert(sc);
                }
                if !same.contains(&sc) {
                    map.s2p.entry(sc).or_insert(pc);
                }
            }
        }

        for &(from, to) in p2s_overrides {
            map.p2s.insert(from, to);
        }
        map
    }

    /// A letter the primary layout types (for US English: `a-z`, `A-Z`).
    pub fn is_primary_letter(&self, c: char) -> bool {
        self.primary_letters.contains(&c)
    }

    /// A letter the secondary layout types and the primary does not.
    pub fn is_secondary_letter(&self, c: char) -> bool {
        self.secondary_letters.contains(&c)
    }

    /// Direction a letter converts in, or `None` for a non-letter (FR-5.1).
    pub fn letter_direction(&self, c: char) -> Option<Direction> {
        if self.is_primary_letter(c) {
            Some(Direction::PrimaryToSecondary)
        } else if self.is_secondary_letter(c) {
            Some(Direction::SecondaryToPrimary)
        } else {
            None
        }
    }

    fn table(&self, dir: Direction) -> &HashMap<char, char> {
        match dir {
            Direction::PrimaryToSecondary => &self.p2s,
            Direction::SecondaryToPrimary => &self.s2p,
        }
    }

    /// Map one character in a direction (FR-5.3).
    ///
    /// A character missing from the map of its direction but present in the
    /// other one is typed by only one of the two layouts, so it was typed in that
    /// layout: it is mapped with the other map. Decision D32. Otherwise the
    /// character is unchanged.
    pub fn lookup(&self, c: char, dir: Direction) -> char {
        if let Some(&m) = self.table(dir).get(&c) {
            return m;
        }
        if let Some(&m) = self.table(dir.other()).get(&c) {
            return m;
        }
        c
    }

    /// Entries of one map, sorted by source character, for `--dump-map`.
    pub fn entries(&self, dir: Direction) -> Vec<(char, char)> {
        let mut v: Vec<(char, char)> = self.table(dir).iter().map(|(&a, &b)| (a, b)).collect();
        v.sort_unstable();
        v
    }

    /// True when both maps are empty, for example when a table could not be read.
    pub fn is_empty(&self) -> bool {
        self.p2s.is_empty() && self.s2p.is_empty()
    }

    fn is_latin_upper(&self, c: char) -> bool {
        c.is_uppercase() && self.is_primary_letter(c)
    }
}

fn lower_key(c: char) -> char {
    let mut it = c.to_lowercase();
    match (it.next(), it.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Convert text typed in the wrong layout (FR-5).
///
/// The output has the same number of characters as the input; every character
/// is mapped one to one or left as it is. Runs in linear time.
pub fn convert(text: &str, map: &LayoutMap) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 {
        return String::new();
    }

    let dir: Vec<Option<Direction>> = chars.iter().map(|&c| map.letter_direction(c)).collect();

    // FR-5.4: "every letter in the text, of any script, is a Latin uppercase letter".
    let mut letter_count = 0usize;
    let mut all_upper_latin = true;
    for &c in &chars {
        if c.is_alphabetic() {
            letter_count += 1;
            if !map.is_latin_upper(c) {
                all_upper_latin = false;
            }
        }
    }
    let caps_lock = letter_count >= 2 && all_upper_latin;

    // Which Latin capitals are kept unchanged (FR-5.4 rules 1 and 3).
    let mut kept = vec![false; n];
    if !caps_lock {
        let mut i = 0;
        while i < n {
            if !map.is_latin_upper(chars[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && map.is_latin_upper(chars[i]) {
                i += 1;
            }
            let run_len = i - start;
            for j in start..i {
                // Rule 1: followed by something that is neither a Latin letter nor a space.
                let rule1 = !all_upper_latin
                    && j + 1 < n
                    && !map.is_primary_letter(chars[j + 1])
                    && chars[j + 1] != ' ';
                // Rule 3: acronym, a run of 2 or more capitals.
                let rule3 = run_len >= 2;
                kept[j] = rule1 || rule3;
            }
        }
    }

    // Nearest letter before / after each position, and word bounds (FR-5.2).
    let mut prev_letter: Vec<Option<usize>> = vec![None; n];
    let mut last = None;
    for i in 0..n {
        prev_letter[i] = last;
        if dir[i].is_some() {
            last = Some(i);
        }
    }
    let mut next_letter: Vec<Option<usize>> = vec![None; n];
    let mut last = None;
    for i in (0..n).rev() {
        next_letter[i] = last;
        if dir[i].is_some() {
            last = Some(i);
        }
    }
    let mut word_start = vec![0usize; n];
    let mut ws = 0;
    for i in 0..n {
        if chars[i].is_whitespace() {
            ws = i + 1;
        }
        word_start[i] = ws;
    }
    let mut word_end = vec![0usize; n];
    let mut we = n;
    for i in (0..n).rev() {
        if chars[i].is_whitespace() {
            we = i;
        }
        word_end[i] = we; // exclusive
    }

    let mut out = String::with_capacity(text.len() + 8);
    for i in 0..n {
        let c = chars[i];
        let mapped = match dir[i] {
            Some(d) => {
                if kept[i] {
                    c
                } else if map.is_latin_upper(c) {
                    map.lookup(lower_key(c), d)
                } else {
                    map.lookup(c, d)
                }
            }
            None => {
                let in_word = !c.is_whitespace();
                let ctx = None
                    .or(prev_letter[i].filter(|&j| in_word && j >= word_start[i]))
                    .or(next_letter[i].filter(|&j| in_word && j < word_end[i]))
                    .or(prev_letter[i])
                    .or(next_letter[i]);
                match ctx {
                    // FR-5.2a: punctuation next to a kept capital stays.
                    Some(j) if kept[j] => c,
                    Some(j) => map.lookup(c, dir[j].expect("context is a letter")),
                    None => map.lookup(c, Direction::SecondaryToPrimary),
                }
            }
        };
        out.push(mapped);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(u: char, s: char) -> KeyChars {
        KeyChars::new(Some(u), Some(s))
    }

    #[test]
    fn same_char_on_same_key_is_left_out() {
        let m = LayoutMap::from_tables(&[k('1', '!')], &[k('1', '!')], &[]);
        assert!(m.is_empty());
        assert_eq!(m.lookup('1', Direction::PrimaryToSecondary), '1');
    }

    #[test]
    fn first_key_in_scan_order_wins_and_unshifted_beats_shifted() {
        // Key 0 types 'x' shifted in the secondary layout; key 1 types it unshifted.
        let p = [k('a', 'A'), k('b', 'B'), k('c', 'C')];
        let s = [k('1', 'x'), k('x', 'y'), k('x', 'z')];
        let m = LayoutMap::from_tables(&p, &s, &[]);
        assert_eq!(
            m.entries(Direction::SecondaryToPrimary)
                .iter()
                .find(|e| e.0 == 'x'),
            Some(&('x', 'b'))
        );
    }

    #[test]
    fn latin_uppercase_is_not_a_primary_key() {
        let m = LayoutMap::from_tables(&[k('a', 'A')], &[k('ש', 'Q')], &[]);
        assert_eq!(m.entries(Direction::PrimaryToSecondary), vec![('a', 'ש')]);
        assert!(m.is_primary_letter('A'));
        assert!(m.is_secondary_letter('ש'));
    }

    #[test]
    fn override_wins() {
        let m = LayoutMap::from_tables(&[k('\'', '"')], &[k(',', '"')], HEBREW_P2S_OVERRIDES);
        assert_eq!(m.lookup('\u{2019}', Direction::PrimaryToSecondary), ',');
        assert_eq!(m.lookup('\'', Direction::PrimaryToSecondary), ',');
    }

    #[test]
    fn letter_classes() {
        let m = reference::us_hebrew();
        assert!(m.is_primary_letter('q'));
        assert!(m.is_primary_letter('Q'));
        assert!(m.is_secondary_letter('ש'));
        assert!(!m.is_secondary_letter('A'));
        assert_eq!(m.letter_direction('.'), None);
    }

    #[test]
    fn empty_text() {
        assert_eq!(convert("", &reference::us_hebrew()), "");
    }
}
