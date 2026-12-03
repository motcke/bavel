//! Reference key tables for US English and Hebrew, used as test fixtures.
//!
//! Confirmed on 2026-12-02 against the layouts installed on a Windows 11 machine
//! (US `00000409` and Hebrew (Standard, 2018) `0002040D`), read with
//! `ToUnicodeEx` the same way `bavel --dump-map` does. They match SPEC 4.3 and 4.4.

use crate::{KeyChars, LayoutMap, HEBREW_P2S_OVERRIDES, SCAN_VKS};

/// One row per key of [`SCAN_VKS`]: US unshifted, US shifted, Hebrew unshifted, Hebrew shifted.
const ROWS: [[char; 4]; 50] = [
    ['0', ')', '0', '('],
    ['1', '!', '1', '!'],
    ['2', '@', '2', '@'],
    ['3', '#', '3', '#'],
    ['4', '$', '4', '$'],
    ['5', '%', '5', '%'],
    ['6', '^', '6', '^'],
    ['7', '&', '7', '&'],
    ['8', '*', '8', '*'],
    ['9', '(', '9', ')'],
    ['a', 'A', 'ש', 'A'],
    ['b', 'B', 'נ', 'B'],
    ['c', 'C', 'ב', 'C'],
    ['d', 'D', 'ג', 'D'],
    ['e', 'E', 'ק', 'E'],
    ['f', 'F', 'כ', 'F'],
    ['g', 'G', 'ע', 'G'],
    ['h', 'H', 'י', 'H'],
    ['i', 'I', 'ן', 'I'],
    ['j', 'J', 'ח', 'J'],
    ['k', 'K', 'ל', 'K'],
    ['l', 'L', 'ך', 'L'],
    ['m', 'M', 'צ', 'M'],
    ['n', 'N', 'מ', 'N'],
    ['o', 'O', 'ם', 'O'],
    ['p', 'P', 'פ', 'P'],
    ['q', 'Q', '/', 'Q'],
    ['r', 'R', 'ר', 'R'],
    ['s', 'S', 'ד', 'S'],
    ['t', 'T', 'א', 'T'],
    ['u', 'U', 'ו', 'U'],
    ['v', 'V', 'ה', 'V'],
    ['w', 'W', '\'', 'W'],
    ['x', 'X', 'ס', 'X'],
    ['y', 'Y', 'ט', 'Y'],
    ['z', 'Z', 'ז', 'Z'],
    [' ', ' ', ' ', ' '],
    [';', ':', 'ף', ':'],     // OEM_1
    ['/', '?', '.', '?'],     // OEM_2
    ['`', '~', ';', '~'],     // OEM_3
    ['[', '{', ']', '}'],     // OEM_4
    ['\\', '|', '\\', '|'],   // OEM_5
    [']', '}', '[', '{'],     // OEM_6
    ['\'', '"', ',', '"'],    // OEM_7
    ['\0', '\0', '\0', '\0'], // OEM_8: types nothing in either layout
    ['\\', '|', '\\', '|'],   // OEM_102
    ['=', '+', '=', '+'],     // OEM_PLUS
    [',', '<', 'ת', '>'],     // OEM_COMMA
    ['-', '_', '-', '_'],     // OEM_MINUS
    ['.', '>', 'ץ', '<'],     // OEM_PERIOD
];

/// `\0` in [`ROWS`] means the key types nothing.
fn opt(c: char) -> Option<char> {
    (c != '\0').then_some(c)
}

/// US English key table in [`SCAN_VKS`] order.
pub fn us_keys() -> Vec<KeyChars> {
    ROWS.iter()
        .map(|r| KeyChars::new(opt(r[0]), opt(r[1])))
        .collect()
}

/// Hebrew key table in [`SCAN_VKS`] order.
pub fn hebrew_keys() -> Vec<KeyChars> {
    ROWS.iter()
        .map(|r| KeyChars::new(opt(r[2]), opt(r[3])))
        .collect()
}

/// The US / Hebrew map with the Hebrew override.
pub fn us_hebrew() -> LayoutMap {
    debug_assert_eq!(ROWS.len(), SCAN_VKS.len());
    LayoutMap::from_tables(&us_keys(), &hebrew_keys(), HEBREW_P2S_OVERRIDES)
}
/// SPEC appendix B: (input, required Bavel output).
pub const APPENDIX_B: &[(&str, &str)] = &[
    ("akuo", "שלום"),
    ("שלום", "akuo"),
    ("hello world", "יקךךם 'םרךג"),
    ("'םרךג", "world"),
    ("t,h", "אתי"),
    ("tr.", "ארץ"),
    ("t.", "אץ"),
    (".t", "ץא"),
    ("akuo.", "שלוםץ"),
    ("שלום.", "akuo/"),
    ("שלום .t", "akuo ץא"),
    ("akuo, nv bannk?", "שלוםת מה נשממל?"),
    ("שלום, מה שלומך?", "akuo' nv akunl?"),
    ("hello שלום", "יקךךם akuo"),
    ("Hello שלום", "יקךךם akuo"),
    ("AKUO", "שלום"),
    ("HELLO", "יקךךם"),
    ("NASA", "משדש"),
    ("A", "ש"),
    ("Hello World", "יקךךם 'םרךג"),
    ("iPhone", "ןפיםמק"),
    ("Aש", "Aa"),
    ("Hקךךם", "Hello"),
    ("Hקךךם עולם", "Hello guko"),
    ("שלום USA", "akuo USA"),
    ("akuo USA", "שלום USA"),
    ("akuo NASA", "שלום NASA"),
    ("שלום A1", "akuo A1"),
    ("akuo B2B", "שלום B2נ"),
    ("שלום A", "akuo ש"),
    ("A1", "ש1"),
    ("A.", "שץ"),
    ("שלום A-b", "akuo A-נ"),
    ("שלום A\tb", "akuo A\tנ"),
    ("שלום USA.", "akuo USA."),
    ("שלום A,", "akuo A,"),
    ("שלום I'm", "akuo I'צ"),
    ("123 akuo", "123 שלום"),
    ("שורה1", "aurv1"),
    ("vnjhr 1/5", "המחיר 1.5"),
    ("akuo 1.5", "שלום 1ץ5"),
    ("1234", "1234"),
    ("e-mail", "ק-צשןך"),
    ("www.google.com", "'''ץעםםעךקץבםצ"),
    ("גכ'", "dfw"),
    ("גםמ,א", "don't"),
    ("ש,", "a'"),
    ("ש/", "aq"),
    ("ש;", "a`"),
    (",", "'"),
    ("/", "q"),
    (";", "`"),
    (".", "/"),
    ("'", "w"),
    ("w", "'"),
    ("`", ";"),
    ("a'", "ש,"),
    ("a,", "שת"),
    ("a;", "שף"),
    ("a?", "ש?"),
    ("a~", "ש~"),
    ("ש]", "a["),
    ("ש)", "a("),
    ("(test)", ")אקדא("),
    ("<a>", ">ש<"),
    ("[x]", "]ס["),
    ("{x}", "}ס{"),
    ("a{", "ש}"),
    ("a|", "ש|"),
    ("\"quote\"", "\"/וםאק\""),
    ("שורה1\nakuo", "aurv1\nשלום"),
];
