//! Suggests fields on the pages of fuzzed files (`extract_entry::field_suggest`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::extract_entry::field_suggest(data));
