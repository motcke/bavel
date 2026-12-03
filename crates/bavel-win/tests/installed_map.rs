//! Build the map from the installed layouts and run appendix B against it.
//! Skips when US English or Hebrew is not installed.
#![cfg(windows)]

use bavel_core::{convert, reference::APPENDIX_B};
use bavel_win::layout_pair::{primary_lang, LANG_HEBREW};
use bavel_win::layouts;

fn pair() -> Option<(u64, u64)> {
    let installed = layouts::installed();
    let us = installed
        .iter()
        .copied()
        .find(|&h| h as u32 & 0xFFFF == 0x0409)?;
    let he = installed
        .iter()
        .copied()
        .find(|&h| primary_lang(h) == LANG_HEBREW)?;
    Some((us, he))
}

#[test]
fn appendix_b_on_installed_layouts() {
    let Some((us, he)) = pair() else {
        eprintln!("skipped: US English and Hebrew are not both installed");
        return;
    };
    let map = layouts::build_map(us, he);
    let mut failures = Vec::new();
    for &(input, want) in APPENDIX_B {
        let got = convert(input, &map);
        if got != want {
            failures.push(format!("{input:?}: want {want:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn installed_tables_match_reference() {
    let Some((us, he)) = pair() else { return };
    assert_eq!(layouts::key_table(us), bavel_core::reference::us_keys());
    assert_eq!(layouts::key_table(he), bavel_core::reference::hebrew_keys());
}
