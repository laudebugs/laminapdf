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
    assert!(replay("fuzz/seeds") >= 20, "the seeds are missing");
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

/// Every file of a seed folder.
fn seeds(name: &str) -> Vec<Vec<u8>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fuzz/seeds/{name}"));
    std::fs::read_dir(dir)
        .unwrap()
        .map(|f| std::fs::read(f.unwrap().path()).unwrap())
        .collect()
}

#[test]
fn every_prefix_and_flipped_byte_of_a_signature_input_reads_or_fails_cleanly() {
    for seed in seeds("signature_parse") {
        // Whole files cost a validation each: sample them; the DER inputs are small, so all.
        let step = if seed.starts_with(b"%PDF") { 41 } else { 1 };
        for end in (0..seed.len()).step_by(step) {
            common::fuzz_entry::signature_parse(&seed[..end]);
        }
        for at in (0..seed.len()).step_by(step) {
            let mut copy = seed.clone();
            copy[at] ^= 0xff;
            common::fuzz_entry::signature_parse(&copy);
        }
    }
}

#[test]
fn every_cut_and_flipped_byte_of_a_revision_input_is_classified_cleanly() {
    for seed in seeds("revision_diff") {
        // The two control bytes choose where the signed part ends: sample the whole range, and
        // flip bytes of the file itself.
        for cut in (0..=65_535u32).step_by(4_099) {
            let mut copy = seed.clone();
            copy[0] = u8::try_from(cut >> 8).unwrap();
            copy[1] = u8::try_from(cut & 0xff).unwrap();
            common::fuzz_entry::revision_diff(&copy);
        }
        common::fuzz_entry::revision_diff(&seed);
        for at in (2..seed.len()).step_by(577) {
            let mut copy = seed.clone();
            copy[at] ^= 0xff;
            common::fuzz_entry::revision_diff(&copy);
        }
        for end in (0..seed.len()).step_by(997) {
            common::fuzz_entry::revision_diff(&seed[..end]);
        }
    }
}
