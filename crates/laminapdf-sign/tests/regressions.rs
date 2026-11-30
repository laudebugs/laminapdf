//! Replays the `sign_cert` fuzz target's saved crash inputs (`fixtures/regressions/sign_cert/`)
//! and its seeds (`fuzz/seeds/sign_cert/`) through the target's own entry point, so a fixed crash
//! stays fixed and the seeds stay clean.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use std::path::Path;

use common::fuzz_entry::TARGETS;

fn replay(folder: &str) -> usize {
    let mut count = 0;
    for (name, entry) in TARGETS {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../{folder}/{name}"));
        let Ok(inputs) = std::fs::read_dir(&dir) else {
            continue;
        };
        for input in inputs {
            entry(&std::fs::read(input.unwrap().path()).unwrap());
            count += 1;
        }
    }
    count
}

#[test]
fn every_saved_crash_input_runs_clean() {
    replay("fixtures/regressions");
}

#[test]
fn every_seed_runs_clean() {
    assert!(replay("fuzz/seeds") >= 8, "the seeds are missing");
}

#[test]
fn every_prefix_and_flipped_byte_of_a_certificate_reads_or_fails_cleanly() {
    let id = laminapdf_sign::test_support::p256_identity();
    let cert = &id.certificates[0];
    for end in 0..cert.len() {
        common::fuzz_entry::sign_cert(&cert[..end]);
    }
    for at in 0..cert.len() {
        let mut copy = cert.clone();
        copy[at] ^= 0xff;
        common::fuzz_entry::sign_cert(&copy);
    }
}
