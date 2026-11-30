//! Reads a fuzzed form script as a field's helper call, writes the behaviour it reads as the
//! helper calls Acrobat writes, and reads those back (`fuzz_entry::af_write`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::fuzz_entry::af_write(data));
