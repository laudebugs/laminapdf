//! Reads fuzzed bytes as the signer's X.509 certificate and as an ECDSA signature value, the two
//! inputs `laminapdf-sign` takes from outside (`sign_entry::sign_cert`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::sign_entry::sign_cert(data));
