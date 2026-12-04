//! The `redact` fuzz target's entry over the redaction, corpus and example files and every minimised crash in
//! `fixtures/regressions/redact/` (ADR 0018 tier 9), behind the engine's `cfg`.
#![cfg(laminapdf_unstable_redaction)]

mod common;

use common::redact_fuzz_entry::redact;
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
