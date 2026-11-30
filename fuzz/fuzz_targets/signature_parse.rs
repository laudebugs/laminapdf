//! Reads fuzzed bytes as every input the signature validator takes from outside: a certificate, a
//! CMS `SignedData` or timestamp token, an OCSP response, a CRL, a signature dictionary and a whole
//! file (`sign_entry::signature_parse`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| laminapdf_fuzz::sign_entry::signature_parse(data));
