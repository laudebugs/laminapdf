//! Reads arbitrary bytes as a PDF, marks areas the bytes pick on its first page and applies them,
//! checking that no glyph the marks selected is left (`redact_entry::redact`). Built with
//! `--cfg laminapdf_unstable_redaction` (`cargo xtask fuzz` sets it); without it the target does
//! nothing.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    #[cfg(laminapdf_unstable_redaction)]
    laminapdf_fuzz::redact_entry::redact(data);
    #[cfg(not(laminapdf_unstable_redaction))]
    let _ = data;
});
