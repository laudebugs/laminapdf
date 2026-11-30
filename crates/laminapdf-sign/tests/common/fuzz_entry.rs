//! The `sign_cert` fuzz target's entry point (ADR 0018 tier 9), shared by `fuzz/` and this
//! crate's `tests/regressions.rs`, which replays every saved crash input and every seed through
//! it. The two inputs the crate takes from outside: the signer's certificate and an ECDSA
//! signature value.

use laminapdf_sign::{SignatureAlgorithm, certificate_algorithm, ecdsa_signature_to_der};

/// A fuzz target's entry point.
pub type Entry = fn(&[u8]);

/// The targets, by name.
pub const TARGETS: [(&str, Entry); 1] = [("sign_cert", sign_cert)];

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
