//! ADR 0018 tier 9: every minimised fuzz crash in `fixtures/regressions/<target>/` is
//! replayed through the same entry point its fuzz target calls (`common::fuzz_entry`), so a
//! fixed crash stays fixed. Inputs are raw bytes, exactly what the fuzzer fed the target.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test helpers outside #[test] fns: a panic here is a test failure"
)]

mod common;

use common::fixtures_dir;
use common::fuzz_entry::{
    FLATE_SEED_PARAMS, TARGETS, af_script, af_write, flate, form_tree, page_tree, wrap_page_tree, xfa_packets,
    xmp_parse,
};

#[test]
fn every_saved_crash_input_replays_without_a_panic() {
    let root = fixtures_dir().join("regressions");
    for (target, entry) in TARGETS {
        let dir = root.join(target);
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        for file in files {
            let path = file.unwrap().path();
            entry(&std::fs::read(&path).unwrap());
        }
    }
}

#[test]
fn every_regressions_folder_is_a_fuzz_target() {
    let Ok(dirs) = std::fs::read_dir(fixtures_dir().join("regressions")) else {
        return;
    };
    for dir in dirs {
        let name = dir.unwrap().file_name().to_string_lossy().into_owned();
        // `content`, the save targets (`ops_json`, `save_roundtrip`, `copy_pages`), `extract_text`, `markdown`,
        // `engine_protocol_decode` and the extractor's targets (`extract`, `extract_images`,
        // `field_suggest`) are replayed by laminapdf-content's, laminapdf-save's, laminapdf-text's,
        // laminapdf-build's, laminapdf-desktop-protocol's and laminapdf-extract's own
        // `tests/regressions.rs`; `content_append_scan` by laminapdf-content's `tests/append.rs`,
        // `content_ir` by its `tests/ir.rs`; `xfdf` and `fdf` by laminapdf-interchange's
        // `tests/regressions.rs`, `sign_cert`, `signature_parse` and `revision_diff` by laminapdf-sign's, `redact` by laminapdf-ops' `tests/redact_regressions.rs`.
        let elsewhere = matches!(
            name.as_str(),
            "content"
                | "content_append_scan"
                | "content_ir"
                | "ops_json"
                | "save_roundtrip"
                | "copy_pages"
                | "extract"
                | "extract_images"
                | "field_suggest"
                | "extract_text"
                | "markdown"
                | "engine_protocol_decode"
                | "xfdf"
                | "redact"
                | "fdf"
                | "sign_cert"
                | "signature_parse"
                | "revision_diff"
                | "redact"
        );
        assert!(
            elsewhere || TARGETS.iter().any(|(t, _)| *t == name),
            "fixtures/regressions/{name} is no fuzz target"
        );
    }
}

#[test]
fn the_page_tree_wrapper_reaches_the_intermediate_node_page() {
    let doc = common::open(&wrap_page_tree(b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>")).unwrap();
    let pages = doc.pages().unwrap();
    let inherited = pages.get(1).unwrap().crop_box().unwrap().map(|r| r.to_array());
    assert_eq!((pages.len(), inherited), (2, Some([0.0, 0.0, 10.0, 10.0])));
}

#[test]
fn the_page_tree_entry_accepts_a_tree_body() {
    page_tree(b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>");
}

#[test]
fn a_flate_seed_is_a_stream_followed_by_parameters() {
    let mut seed = laminapdf_syntax::filters::flate_encode(b"hello");
    seed.extend(FLATE_SEED_PARAMS);
    flate(&seed);
}

#[test]
fn the_xmp_entry_accepts_every_golden_packet() {
    for entry in std::fs::read_dir(fixtures_dir().join("golden/xmp")).unwrap() {
        xmp_parse(&std::fs::read(entry.unwrap().path()).unwrap());
    }
}

/// The `form_tree` entry's checks hold on the form fixtures, a signed form and its own seed.
#[test]
fn form_tree_reads_the_form_fixtures_and_its_seed() {
    let root = fixtures_dir();
    for path in [
        "forms/actions.pdf",
        "forms/fields.pdf",
        "forms/reconcile.pdf",
        "forms/tabs.pdf",
        "signed/form-locked-include.pdf",
    ] {
        form_tree(&std::fs::read(root.join(path)).unwrap());
    }
    form_tree(&std::fs::read(root.join("../fuzz/seeds/form_tree/fields.txt")).unwrap());
}

/// The `af_script` entry's checks hold on its seeds: every helper-call shape of
/// `fixtures/forms/scripts.pdf`, each with a typed value.
#[test]
fn af_script_reads_its_seeds() {
    let dir = fixtures_dir().join("../fuzz/seeds/af_script");
    let mut seeds = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        af_script(&std::fs::read(entry.unwrap().path()).unwrap());
        seeds += 1;
    }
    assert!(seeds > 20, "{seeds} seeds");
}

/// The `af_write` entry reads its own seeds and writes each behaviour back unchanged.
#[test]
fn af_write_writes_back_what_it_reads_from_its_seeds() {
    let mut seeds = 0;
    for dir in ["af_script", "af_write"] {
        for entry in std::fs::read_dir(fixtures_dir().join("../fuzz/seeds").join(dir)).unwrap() {
            af_write(&std::fs::read(entry.unwrap().path()).unwrap());
            seeds += 1;
        }
    }
    assert!(seeds > 30, "{seeds} seeds");
}

/// The `xfa_packets` entry's checks hold on both XFA fixtures and on every one of its seeds.
#[test]
fn xfa_packets_reads_the_xfa_fixtures_and_its_seeds() {
    let root = fixtures_dir();
    for path in ["forms/xfa-static.pdf", "forms/xfa-dynamic.pdf"] {
        xfa_packets(&std::fs::read(root.join(path)).unwrap());
    }
    let mut seeds = 0;
    for entry in std::fs::read_dir(root.join("../fuzz/seeds/xfa_packets")).unwrap() {
        xfa_packets(&std::fs::read(entry.unwrap().path()).unwrap());
        seeds += 1;
    }
    assert!(seeds >= 4, "{seeds} seeds");
}
