//! SPEC 7.3: round trip, length and newline properties, and FR-5.6 (no length limit).

use bavel_core::{convert, reference};
use proptest::prelude::*;
use std::time::Instant;

const PRIMARY_LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
const SECONDARY_LETTERS: &str = "אבגדהוזחטיכךלמםנןסעפףצץקרשת";

fn letters_of(set: &'static str) -> impl Strategy<Value = String> {
    let chars: Vec<char> = set.chars().collect();
    proptest::collection::vec(proptest::sample::select(chars), 0..40)
        .prop_map(|v| v.into_iter().collect())
}

fn any_text() -> impl Strategy<Value = String> {
    let mut pool: Vec<char> = PRIMARY_LETTERS
        .chars()
        .chain(SECONDARY_LETTERS.chars())
        .collect();
    pool.extend("ABCXYZ0123456789 \n\t.,;'/[]{}()<>?!\"`~-=_+\\|😀é’\r".chars());
    proptest::collection::vec(proptest::sample::select(pool), 0..80)
        .prop_map(|v| v.into_iter().collect())
}

proptest! {
    #[test]
    fn round_trip_primary_letters(s in letters_of(PRIMARY_LETTERS)) {
        let map = reference::us_hebrew();
        prop_assert_eq!(convert(&convert(&s, &map), &map), s);
    }

    // Hebrew letters on keys that type punctuation in English (ף ת ץ) convert to
    // text with no letters, which FR-5.2 converts back as secondary to primary.
    // The round trip therefore holds when the text has at least one other letter
    // (decision D33).
    #[test]
    fn round_trip_secondary_letters(s in letters_of(SECONDARY_LETTERS)) {
        prop_assume!(s.chars().any(|c| !"ףתץ".contains(c)) || s.is_empty());
        let map = reference::us_hebrew();
        prop_assert_eq!(convert(&convert(&s, &map), &map), s);
    }

    #[test]
    fn length_in_chars_is_kept(s in any_text()) {
        let map = reference::us_hebrew();
        prop_assert_eq!(convert(&s, &map).chars().count(), s.chars().count());
    }

    #[test]
    fn newlines_stay_in_place(s in any_text()) {
        let map = reference::us_hebrew();
        let out = convert(&s, &map);
        let pos = |t: &str| t.chars().enumerate().filter(|(_, c)| *c == '\n' || *c == '\r').map(|(i, _)| i).collect::<Vec<_>>();
        prop_assert_eq!(pos(&out), pos(&s));
    }
}

#[test]
fn one_megabyte() {
    let map = reference::us_hebrew();
    let unit = "akuo nv bannk? שלום, מה שלומך? USA 1.5\n";
    let text: String = unit.repeat(1_000_000 / unit.len() + 1);
    let start = Instant::now();
    let out = convert(&text, &map);
    let elapsed = start.elapsed();
    assert_eq!(out.chars().count(), text.chars().count());
    eprintln!("1 MB converted in {elapsed:?}");
    // FR-5.6: the 50 ms goal is for release builds; debug builds get slack.
    let limit_ms = if cfg!(debug_assertions) { 2000 } else { 50 };
    assert!(elapsed.as_millis() < limit_ms, "took {elapsed:?}");
}
