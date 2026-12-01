//! The `sign_cert` fuzz target's entry point (ADR 0018 tier 9), shared by `fuzz/` and this
//! crate's `tests/regressions.rs`, which replays every saved crash input and every seed through
//! it. The two inputs the crate takes from outside: the signer's certificate and an ECDSA
//! signature value.

use laminapdf_sign::{SignatureAlgorithm, certificate_algorithm, ecdsa_signature_to_der};

/// A fuzz target's entry point.
pub type Entry = fn(&[u8]);

/// The targets, by name.
pub const TARGETS: [(&str, Entry); 3] = [
    ("sign_cert", sign_cert),
    ("signature_parse", signature_parse),
    ("revision_diff", revision_diff),
];

/// Reads `data` as a certificate and as an ECDSA signature for each algorithm. A certificate that
/// reads names a supported algorithm; a signature that converts is DER that converts to itself.
///
/// # Panics
/// On a violated invariant: that is what the fuzzer looks for.
pub fn sign_cert(data: &[u8]) {
    if let Ok(algorithm) = certificate_algorithm(data) {
        assert!(SignatureAlgorithm::ALL.contains(&algorithm));
    }
    for algorithm in SignatureAlgorithm::ALL {
        if let Ok(der) = ecdsa_signature_to_der(algorithm, data) {
            assert_eq!(ecdsa_signature_to_der(algorithm, &der).as_deref(), Ok(&der[..]));
        }
    }
}

/// Reads `data` as every input the validator takes from outside: a certificate, a CMS
/// `SignedData` or timestamp token, an OCSP response, a CRL, a signature dictionary, and a whole
/// file. A signature is never valid when no verifier vouches for one.
///
/// # Panics
/// On a violated invariant: that is what the fuzzer looks for.
pub fn signature_parse(data: &[u8]) {
    laminapdf_sign::exercise::signature_parse(data);
}

/// Reads `data` (two control bytes and a file) as a file whose first part a signature signed, and
/// classifies what follows it. The verdict is never `NotChecked`, is the same when asked twice,
/// and is `Other` whenever the file cannot be read or bounded.
///
/// # Panics
/// On a violated invariant: that is what the fuzzer looks for.
pub fn revision_diff(data: &[u8]) {
    laminapdf_sign::exercise::revision_diff(data);
}
