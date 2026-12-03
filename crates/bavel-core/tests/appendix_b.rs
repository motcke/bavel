//! SPEC appendix B, one row per case: (input, required Bavel output).
//! The "dump" rows are included: the shifted symbols were confirmed against the
//! installed layouts on 2026-12-02 (see `reference.rs`).

use bavel_core::{convert, reference};

use bavel_core::reference::APPENDIX_B as ROWS;

#[test]
fn appendix_b() {
    let map = reference::us_hebrew();
    let mut failures = Vec::new();
    for &(input, want) in ROWS {
        let got = convert(input, &map);
        if got != want {
            failures.push(format!("{input:?}: want {want:?}, got {got:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} rows failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn word_apostrophe_override() {
    // SPEC 4.1 step 6: Word's U+2019 in English context maps to the Hebrew `,`.
    let map = reference::us_hebrew();
    assert_eq!(convert("don\u{2019}t", &map), "גםמ,א");
}

#[test]
fn emoji_and_nikud_unchanged_and_not_split() {
    let map = reference::us_hebrew();
    assert_eq!(convert("akuo 😀", &map), "שלום 😀");
    assert_eq!(convert("שָׁלוֹם", &map), "aָׁkuֹo");
    assert_eq!(convert("é akuo", &map), "é שלום");
}

#[test]
fn crlf_and_tabs_kept() {
    let map = reference::us_hebrew();
    assert_eq!(convert("akuo\r\nguko\t!", &map), "שלום\r\nעולם\t!");
}
