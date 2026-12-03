//! Reads arbitrary bytes as a PDF, sanitises every category, saves it and checks that nothing
//! removed is left in what comes out (`save_entry::sanitise`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::save_entry::sanitise(data));
