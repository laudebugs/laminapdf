//! The `redact` fuzz target's entry over the redaction, corpus and example files and every minimised crash in
//! `fixtures/regressions/redact/` (ADR 0018 tier 9), behind the engine's `cfg`.
#![cfg(laminapdf_unstable_redaction)]

mod common;

use common::redact_fuzz_entry::{PageText, redact};
use laminapdf_test_fixtures::fixtures_dir;

#[test]
fn every_redaction_fixture_and_regression_is_applied_or_refused() {
    let mut seen = 0;
    for dir in ["redaction", "corpus", "golden/examples", "regressions/redact"] {
        let Ok(entries) = std::fs::read_dir(fixtures_dir().join(dir)) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "pdf") || dir.starts_with("regressions") {
                redact(&std::fs::read(&path).unwrap());
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "no redaction fixture was read");
}

// #1109: the redaction moved the line's kept words together, as designed, and the check, reading
// the page with no spaces, found them spelling a removed word.
#[test]
fn kept_words_moved_together_should_not_spell_a_removed_one() {
    let path = fixtures_dir().join("regressions/redact/crash-18289955fc2d1a71ab8840434500a184b8c52718");
    redact(&std::fs::read(path).unwrap());
}

// #1109: glyphs mapped to no text all read as U+FFFD, so the kept ones matched the removed.
#[test]
fn a_stretch_of_unmapped_glyphs_should_not_be_judged() {
    let path = fixtures_dir().join("regressions/redact/crash-3776f6b05a35b605b9171f11f749a5a76867475e");
    redact(&std::fs::read(path).unwrap());
}

// #1109's review: a page that places its words apart spells no gap between them, so a stretch of
// several words is found in its text with the spaces dropped.
#[test]
fn a_stretch_of_words_should_be_found_on_a_page_that_spells_no_gaps() {
    let stretch = ["Jo".to_owned(), "Bartholomew".to_owned()];
    let before = PageText::from_text("Name:JoBartholomewhere");
    assert_eq!(before.occurrences(&PageText::from_text("Name:here"), &stretch), (1, 0));
    assert_eq!(before.occurrences(&before, &stretch), (1, 1));
}

// #1109's review: on a page that spaces its words, the stretch stays judged word by word after the
// redaction too, where the kept words moved together can spell it with no space.
#[test]
fn kept_words_moved_together_should_not_spell_a_removed_stretch_of_words() {
    let stretch = ["ab".to_owned(), "cd".to_owned()];
    let before = PageText::from_text("x ab cd y");
    assert_eq!(before.occurrences(&PageText::from_text("x abcd y"), &stretch), (1, 0));
}
