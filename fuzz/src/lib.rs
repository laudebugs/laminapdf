//! Shared code for lamina's fuzz targets. The entry points and `exercise` are the very files
//! laminapdf-model's integration tests use (`crates/laminapdf-model/tests/common/`), and
//! laminapdf-content's for the `content` target (`crates/laminapdf-content/tests/common/`),
//! included here so a target and its regression replay (`tests/regressions.rs`) run the same
//! code.

#[path = "../../crates/laminapdf-model/tests/common/exercise.rs"]
pub mod exercise;
#[path = "../../crates/laminapdf-model/tests/common/fuzz_entry.rs"]
pub mod fuzz_entry;
#[path = "../../crates/laminapdf-content/tests/common/fuzz_entry.rs"]
pub mod content_entry;
/// The `content_ir` target's entry point, shared with laminapdf-content's `tests/ir.rs`. It
/// builds on the `content` target's small file, so it sits beside its own copy of that entry,
/// as it does in the crate's `tests/common/`.
#[path = "."]
pub mod ir_entry {
    #[path = "../../crates/laminapdf-content/tests/common/fuzz_entry.rs"]
    pub mod fuzz_entry;
    #[path = "../../crates/laminapdf-content/tests/common/ir_fuzz_entry.rs"]
    pub mod ir_fuzz_entry;
}
/// The `content_append_scan` target's entry point, shared with laminapdf-content's `tests/append.rs`.
#[path = "../../crates/laminapdf-content/tests/common/append_fuzz_entry.rs"]
pub mod append_entry;
/// The `annots` target's entry point, shared with laminapdf-ops' `tests/annotations.rs`.
#[path = "../../crates/laminapdf-ops/tests/common/annot_fuzz_entry.rs"]
pub mod annot_entry;
/// The `rich_text` target's entry point, shared with laminapdf-ops' `tests/freetext.rs`.
#[path = "../../crates/laminapdf-ops/tests/common/rich_text_fuzz_entry.rs"]
pub mod rich_text_entry;
/// The `redact` target's entry point, shared with laminapdf-ops' `tests/redact_regressions.rs`; it
/// builds only with `--cfg laminapdf_unstable_redaction`, like the engine it exercises.
#[cfg(laminapdf_unstable_redaction)]
#[path = "../../crates/laminapdf-ops/tests/common/redact_fuzz_entry.rs"]
pub mod redact_entry;
/// The save targets' entry points (`ops_json`, `save_roundtrip`, `copy_pages`), shared with
/// laminapdf-save's `tests/regressions.rs`.
#[path = "../../crates/laminapdf-save/tests/common/fuzz_entry.rs"]
pub mod save_entry;
/// What `copy_pages` copies with (`save_entry` reaches it as `super::copy`).
#[path = "../../crates/laminapdf-save/tests/common/copy.rs"]
pub mod copy;
/// The `extract_text` target's entry point, shared with laminapdf-text's `tests/regressions.rs`.
#[path = "../../crates/laminapdf-text/tests/common/fuzz_entry.rs"]
pub mod text_entry;
/// The `extract` target's entry point, shared with laminapdf-extract's `tests/regressions.rs`.
#[path = "../../crates/laminapdf-extract/tests/common/fuzz_entry.rs"]
pub mod extract_entry;
/// The `markdown` target's entry point, shared with laminapdf-build's `tests/regressions.rs`.
#[path = "../../crates/laminapdf-build/tests/common/fuzz_entry.rs"]
pub mod markdown_entry;
/// The `document` target's entry point, shared with laminapdf-build's `tests/document_regressions.rs`.
#[path = "../../crates/laminapdf-build/tests/common/document_fuzz_entry.rs"]
pub mod document_entry;
/// The `engine_protocol_decode` target's entry point, shared with laminapdf-desktop-protocol's
/// `tests/regressions.rs`.
#[path = "../../crates/laminapdf-desktop-protocol/tests/common/fuzz_entry.rs"]
pub mod protocol_entry;
/// The `xfdf` and `fdf` targets' entry points, shared with laminapdf-interchange's
/// `tests/regressions.rs`.
#[path = "../../crates/laminapdf-interchange/tests/common/fuzz_entry.rs"]
pub mod interchange_entry;
/// The `sign_cert` target's entry point, shared with laminapdf-sign's `tests/regressions.rs`.
#[path = "../../crates/laminapdf-sign/tests/common/fuzz_entry.rs"]
pub mod sign_entry;
