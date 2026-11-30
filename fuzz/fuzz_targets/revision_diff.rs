//! Reads fuzzed bytes as a file whose first part a signature signed (two control bytes choose
//! where) and classifies what follows (`sign_entry::revision_diff`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::sign_entry::revision_diff(data));
