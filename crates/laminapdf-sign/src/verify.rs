//! Checking a signature value is the one place validation needs a public-key primitive, so it is
//! a trait the caller supplies ([ADR 0020] §7, [ADR 0016]): the WebAssembly modules carry no
//! curve and no RSA code, so the page hands each check to WebCrypto; native callers use
//! [`SoftwareVerifier`] (feature `software-verifier`). Everything else (digests, DER, chains,
//! structure, time) is this crate's own.
//!
//! WebCrypto answers asynchronously and a WebAssembly call cannot wait, so a browser validates
//! in two calls: [`collect_checks`](crate::collect_checks) runs the validation with a
//! [`RecordingVerifier`] and lists every distinct check it makes, the page verifies them all, and
//! [`validate_signatures`](crate::validate_signatures) runs again with a [`ReplayVerifier`] holding
//! the answers. The checks asked depend on the file and the options only, never on an answer, and
//! each answer is bound to the check it answers by the check's fingerprint: a list that is not the
//! one the validation asks for is refused, never matched up by position. The answers are input
//! from the caller's own trust domain: a page that lies about them can make any signature valid.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
//! [ADR 0016]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0016-package-design.md

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A digest algorithm a signature may use. SHA-1 is read and reported as weak; lamina never
/// writes it.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HashAlgorithm {
    /// SHA-1: weak, validated only.
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

impl HashAlgorithm {
    /// Every algorithm.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 4] = [Self::Sha1, Self::Sha256, Self::Sha384, Self::Sha512];

    /// The name the bindings use: `sha1`, `sha256`, `sha384` or `sha512`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha384 => "sha384",
            Self::Sha512 => "sha512",
        }
    }

    /// The digest's length in bytes.
    pub(crate) const fn len(self) -> usize {
        match self {
            Self::Sha1 => 20,
            Self::Sha256 => 32,
            Self::Sha384 => 48,
            Self::Sha512 => 64,
        }
    }

    /// `parts` hashed in order.
    pub(crate) fn digest(self, parts: &[&[u8]]) -> Vec<u8> {
        use sha2::Digest as _;
        match self {
            Self::Sha1 => parts
                .iter()
                .fold(sha1::Sha1::new(), sha2::Digest::chain_update)
                .finalize()
                .to_vec(),
            Self::Sha256 => parts
                .iter()
                .fold(sha2::Sha256::new(), sha2::Digest::chain_update)
                .finalize()
                .to_vec(),
            Self::Sha384 => parts
                .iter()
                .fold(sha2::Sha384::new(), sha2::Digest::chain_update)
                .finalize()
                .to_vec(),
            Self::Sha512 => parts
                .iter()
                .fold(sha2::Sha512::new(), sha2::Digest::chain_update)
                .finalize()
                .to_vec(),
        }
    }
}

/// How a signature value is made from the message and the key.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VerifyScheme {
    /// RSASSA-PKCS1-v1_5 over the message's digest.
    RsaPkcs1v15,
    /// RSASSA-PSS with MGF1 over the same digest and this salt length.
    RsaPss {
        /// The salt's length in bytes.
        salt_len: usize,
    },
    /// ECDSA over the key's curve (P-256 or P-384), the signature as DER.
    Ecdsa,
    /// Ed25519 (the digest is not used).
    Ed25519,
}

impl VerifyScheme {
    /// The names the bindings use, one per scheme: `rsaPkcs1v15`, `rsaPss`, `ecdsa`, `ed25519`.
    ///
    /// Added in 0.7.0.
    pub const NAMES: [&'static str; 4] = ["rsaPkcs1v15", "rsaPss", "ecdsa", "ed25519"];

    /// The scheme's name, one of [`VerifyScheme::NAMES`]. The match is exhaustive, so a new
    /// scheme can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RsaPkcs1v15 => "rsaPkcs1v15",
            Self::RsaPss { .. } => "rsaPss",
            Self::Ecdsa => "ecdsa",
            Self::Ed25519 => "ed25519",
        }
    }
}

/// One check: whether `signature` is the signature of `message` under the key in `spki`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct VerifyRequest {
    /// The scheme.
    pub scheme: VerifyScheme,
    /// The digest the scheme hashes the message with.
    pub digest: HashAlgorithm,
    /// The signer's `SubjectPublicKeyInfo`, DER.
    pub spki: Arc<[u8]>,
    /// What was signed (the DER of the signed attributes, a certificate's `TBSCertificate`, the
    /// bytes of a signed revision).
    pub message: Arc<[u8]>,
    /// The signature value as it was found: DER for ECDSA, the bare value for RSA and Ed25519.
    pub signature: Arc<[u8]>,
}

impl VerifyRequest {
    /// SHA-256 over the scheme, the digest and the length-prefixed key, message and signature:
    /// what binds an answer to the check it answers.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn fingerprint(&self) -> [u8; 32] {
        use sha2::Digest as _;
        let mut hash = sha2::Sha256::new();
        hash.update(self.scheme.name().as_bytes());
        if let VerifyScheme::RsaPss { salt_len } = self.scheme {
            hash.update(salt_len.to_be_bytes());
        }
        hash.update(self.digest.name().as_bytes());
        for part in [&self.spki, &self.message, &self.signature] {
            hash.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            hash.update(part);
        }
        hash.finalize().into()
    }
}

/// What a verifier says of one check.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VerifyOutcome {
    /// The signature is the key's over the message.
    Valid,
    /// It is not.
    Invalid,
    /// The verifier cannot check this (an algorithm or curve it lacks, a key it cannot read, an
    /// answer that never came). Never counted as valid.
    Unsupported,
}

/// Checks signatures: WebCrypto for the browser, `SoftwareVerifier` (feature `software-verifier`) elsewhere.
///
/// Added in 0.7.0.
pub trait SignatureVerifier {
    /// Whether `request.signature` is a signature of `request.message`.
    ///
    /// Added in 0.7.0.
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome;
}

/// Answers every check [`VerifyOutcome::Valid`] and keeps them, so a page can run them itself:
/// the first of the two runs in the browser. Its answers prove nothing; use it only to collect.
///
/// Added in 0.7.0.
#[derive(Debug, Default)]
pub struct RecordingVerifier {
    requests: RefCell<Vec<VerifyRequest>>,
}

impl RecordingVerifier {
    /// A recorder with nothing recorded.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The checks asked of it, in order.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn into_requests(self) -> Vec<VerifyRequest> {
        self.requests.into_inner()
    }
}

impl SignatureVerifier for RecordingVerifier {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        self.requests.borrow_mut().push(request.clone());
        VerifyOutcome::Valid
    }
}

/// Answers each check from a list made elsewhere, in the order [`RecordingVerifier`] recorded
/// them: the second of the two runs in the browser. Each answer carries the
/// [`fingerprint`](VerifyRequest::fingerprint) of the check it answers. A check that is not the
/// one the answer at its position is for, a check past the end of the list, and a check marked
/// unanswerable are [`VerifyOutcome::Unsupported`], never valid; [`ReplayVerifier::is_consistent`]
/// says whether the list was the right one, and a caller must refuse the reports when it is not.
///
/// Added in 0.7.0.
#[derive(Debug)]
pub struct ReplayVerifier {
    answers: Vec<([u8; 32], Option<bool>)>,
    next: Cell<usize>,
    mismatch: Cell<bool>,
}

impl ReplayVerifier {
    /// A verifier holding `answers`: the check's fingerprint and `Some(true)` for a signature
    /// that verified, `Some(false)` for one that did not, `None` for a check the page could not make.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(answers: Vec<([u8; 32], Option<bool>)>) -> Self {
        Self {
            answers,
            next: Cell::new(0),
            mismatch: Cell::new(false),
        }
    }

    /// How many checks were asked of it.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn asked(&self) -> usize {
        self.next.get()
    }

    /// Whether the checks asked were exactly the ones the answers are for, in order: as many, each
    /// with its fingerprint. When not, the reports must not be used.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        !self.mismatch.get() && self.asked() == self.answers.len()
    }
}

impl SignatureVerifier for ReplayVerifier {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        let at = self.next.get();
        self.next.set(at.saturating_add(1));
        match self.answers.get(at) {
            Some((fingerprint, answer)) if *fingerprint == request.fingerprint() => match answer {
                Some(true) => VerifyOutcome::Valid,
                Some(false) => VerifyOutcome::Invalid,
                None => VerifyOutcome::Unsupported,
            },
            _ => {
                self.mismatch.set(true);
                VerifyOutcome::Unsupported
            }
        }
    }
}

/// The most distinct checks one validation asks for, and the most bytes they hold: past either,
/// the rest are unsupported and the reports say so.
pub(crate) const MAX_CHECKS: usize = 4096;
pub(crate) const MAX_CHECK_BYTES: usize = 64 << 20;
/// The most calls of any kind one validation makes, repeats included: hashing a check to find
/// that it repeats costs as much as the bytes it holds, so the calls are bounded too.
pub(crate) const MAX_CALLS: usize = 1 << 16;

/// Wraps the caller's verifier: each distinct check (by fingerprint) reaches it once, in the order
/// first asked, within [`MAX_CHECKS`] and [`MAX_CHECK_BYTES`]. Both runs of a browser validation
/// see the same sequence, so the answers line up.
pub(crate) struct Checks<'v> {
    inner: &'v dyn SignatureVerifier,
    seen: RefCell<BTreeMap<[u8; 32], VerifyOutcome>>,
    bytes: Cell<usize>,
    calls: Cell<usize>,
    exceeded: Cell<bool>,
}

impl<'v> Checks<'v> {
    pub(crate) fn new(inner: &'v dyn SignatureVerifier) -> Self {
        Self {
            inner,
            seen: RefCell::new(BTreeMap::new()),
            bytes: Cell::new(0),
            calls: Cell::new(0),
            exceeded: Cell::new(false),
        }
    }

    /// Whether a check was refused for the size limits.
    pub(crate) fn exceeded(&self) -> bool {
        self.exceeded.get()
    }
}

impl SignatureVerifier for Checks<'_> {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        let calls = self.calls.get().saturating_add(1);
        self.calls.set(calls);
        if calls > MAX_CALLS {
            self.exceeded.set(true);
            return VerifyOutcome::Unsupported;
        }
        let key = request.fingerprint();
        if let Some(known) = self.seen.borrow().get(&key) {
            return *known;
        }
        let size = request.spki.len() + request.message.len() + request.signature.len();
        let total = self.bytes.get().saturating_add(size);
        if self.seen.borrow().len() >= MAX_CHECKS || total > MAX_CHECK_BYTES {
            self.exceeded.set(true);
            return VerifyOutcome::Unsupported;
        }
        self.bytes.set(total);
        let outcome = self.inner.verify(request);
        self.seen.borrow_mut().insert(key, outcome);
        outcome
    }
}

#[cfg(feature = "software-verifier")]
pub use software::SoftwareVerifier;

#[cfg(feature = "software-verifier")]
mod software {
    use p256::pkcs8::DecodePublicKey;
    use signature::hazmat::PrehashVerifier;

    use super::{HashAlgorithm, SignatureVerifier, VerifyOutcome, VerifyRequest, VerifyScheme};

    /// Checks signatures with RustCrypto: ECDSA over P-256 and P-384, RSA (PKCS#1 v1.5 and
    /// PSS) and Ed25519. For native callers; the WebAssembly modules do not carry it.
    ///
    /// Added in 0.7.0.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct SoftwareVerifier;

    impl SignatureVerifier for SoftwareVerifier {
        fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
            let hashed = request.digest.digest(&[&request.message]);
            let outcome = match request.scheme {
                VerifyScheme::Ecdsa => ecdsa(request, &hashed),
                VerifyScheme::RsaPkcs1v15 => rsa_pkcs1(request, &hashed),
                VerifyScheme::RsaPss { salt_len } => rsa_pss(request, &hashed, salt_len),
                VerifyScheme::Ed25519 => ed25519(request),
            };
            outcome.unwrap_or(VerifyOutcome::Unsupported)
        }
    }

    const fn verdict(ok: bool) -> VerifyOutcome {
        if ok {
            VerifyOutcome::Valid
        } else {
            VerifyOutcome::Invalid
        }
    }

    fn ecdsa(request: &VerifyRequest, hashed: &[u8]) -> Option<VerifyOutcome> {
        if let Ok(key) = p256::ecdsa::VerifyingKey::from_public_key_der(&request.spki) {
            let Ok(signature) = p256::ecdsa::Signature::from_der(&request.signature) else {
                return Some(VerifyOutcome::Invalid);
            };
            return Some(verdict(key.verify_prehash(hashed, &signature).is_ok()));
        }
        let key = p384::ecdsa::VerifyingKey::from_public_key_der(&request.spki).ok()?;
        let Ok(signature) = p384::ecdsa::Signature::from_der(&request.signature) else {
            return Some(VerifyOutcome::Invalid);
        };
        Some(verdict(key.verify_prehash(hashed, &signature).is_ok()))
    }

    fn rsa_key(request: &VerifyRequest) -> Option<rsa::PublicKey> {
        rsa::PublicKey::from_public_key_der(&request.spki).ok()
    }

    fn rsa_pkcs1(request: &VerifyRequest, hashed: &[u8]) -> Option<VerifyOutcome> {
        let key = rsa_key(request)?;
        let scheme = match request.digest {
            HashAlgorithm::Sha1 => rsa::Pkcs1v15Sign::new::<sha1::Sha1>(),
            HashAlgorithm::Sha256 => rsa::Pkcs1v15Sign::new::<sha2::Sha256>(),
            HashAlgorithm::Sha384 => rsa::Pkcs1v15Sign::new::<sha2::Sha384>(),
            HashAlgorithm::Sha512 => rsa::Pkcs1v15Sign::new::<sha2::Sha512>(),
        };
        Some(verdict(key.verify(scheme, hashed, &request.signature).is_ok()))
    }

    fn rsa_pss(request: &VerifyRequest, hashed: &[u8], salt_len: usize) -> Option<VerifyOutcome> {
        let key = rsa_key(request)?;
        match request.digest {
            HashAlgorithm::Sha1 => Some(pss::<sha1::Sha1>(&key, hashed, request, salt_len)),
            HashAlgorithm::Sha256 => Some(pss::<sha2::Sha256>(&key, hashed, request, salt_len)),
            HashAlgorithm::Sha384 => Some(pss::<sha2::Sha384>(&key, hashed, request, salt_len)),
            HashAlgorithm::Sha512 => Some(pss::<sha2::Sha512>(&key, hashed, request, salt_len)),
        }
    }

    fn pss<D>(key: &rsa::PublicKey, hashed: &[u8], request: &VerifyRequest, salt_len: usize) -> VerifyOutcome
    where
        D: sha2::Digest + sha2::digest::FixedOutputReset,
    {
        let scheme = rsa::Pss::<D>::new_with_salt(salt_len);
        verdict(key.verify(scheme, hashed, &request.signature).is_ok())
    }

    fn ed25519(request: &VerifyRequest) -> Option<VerifyOutcome> {
        let spki = crate::asn1::whole(&request.spki, false)?;
        let items = crate::asn1::parts(&spki, 0x30)?;
        let (bytes, 0) = crate::asn1::bit_string(items.get(1)?)? else {
            return None;
        };
        let key = ed25519_dalek::VerifyingKey::from_bytes(bytes.try_into().ok()?).ok()?;
        let Ok(signature) = ed25519_dalek::Signature::from_slice(&request.signature) else {
            return Some(VerifyOutcome::Invalid);
        };
        Some(verdict(key.verify_strict(&request.message, &signature).is_ok()))
    }
}

#[cfg(test)]
mod tests {
    use super::{HashAlgorithm, VerifyScheme};

    /// Every scheme has its place in `NAMES`: the match has no wildcard, so a new variant fails
    /// to compile here until it is listed.
    #[test]
    fn names_lists_the_name_of_every_scheme_in_order() {
        const fn place(scheme: VerifyScheme) -> usize {
            match scheme {
                VerifyScheme::RsaPkcs1v15 => 0,
                VerifyScheme::RsaPss { .. } => 1,
                VerifyScheme::Ecdsa => 2,
                VerifyScheme::Ed25519 => 3,
            }
        }
        let all = [
            VerifyScheme::RsaPkcs1v15,
            VerifyScheme::RsaPss { salt_len: 32 },
            VerifyScheme::Ecdsa,
            VerifyScheme::Ed25519,
        ];
        for scheme in all {
            assert_eq!(VerifyScheme::NAMES.get(place(scheme)), Some(&scheme.name()));
        }
        assert_eq!(all.len(), VerifyScheme::NAMES.len());
    }

    #[test]
    fn every_digest_has_its_length_and_a_distinct_name() {
        let names: Vec<&str> = HashAlgorithm::ALL.iter().map(|d| d.name()).collect();
        assert_eq!(names, ["sha1", "sha256", "sha384", "sha512"]);
        for digest in HashAlgorithm::ALL {
            assert_eq!(digest.digest(&[b"abc"]).len(), digest.len());
        }
    }
}

#[cfg(all(test, feature = "software-verifier"))]
mod software_tests {
    use super::{HashAlgorithm, SignatureVerifier, SoftwareVerifier, VerifyOutcome, VerifyRequest, VerifyScheme};
    use crate::asn1::{oid, sequence, tlv};

    /// An Ed25519 key from 32 random bytes of the P-256 generator, and a request over `message`.
    fn ed25519(message: &[u8], tamper: bool) -> VerifyRequest {
        use p256::elliptic_curve::Generate as _;
        let seed: [u8; 32] = p256::ecdsa::SigningKey::generate().to_bytes().into();
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let mut signature = ed25519_dalek::Signer::sign(&key, message).to_bytes();
        if tamper {
            signature[0] ^= 1;
        }
        let spki = sequence([
            sequence([oid(&[0x2b, 0x65, 0x70]).as_slice()]).as_slice(),
            tlv(0x03, &[&[0u8][..], key.verifying_key().as_bytes()].concat()).as_slice(),
        ]);
        VerifyRequest {
            scheme: VerifyScheme::Ed25519,
            digest: HashAlgorithm::Sha512,
            spki: spki.into(),
            message: message.into(),
            signature: signature.as_slice().into(),
        }
    }

    #[test]
    fn ed25519_verifies_and_a_changed_signature_or_message_does_not() {
        assert_eq!(
            SoftwareVerifier.verify(&ed25519(b"signed", false)),
            VerifyOutcome::Valid
        );
        assert_eq!(
            SoftwareVerifier.verify(&ed25519(b"signed", true)),
            VerifyOutcome::Invalid
        );
        let mut other = ed25519(b"signed", false);
        other.message = b"changed".as_slice().into();
        assert_eq!(SoftwareVerifier.verify(&other), VerifyOutcome::Invalid);
    }

    #[test]
    fn a_fingerprint_covers_every_part_of_a_request() {
        let base = ed25519(b"signed", false);
        let mut variants = Vec::new();
        for edit in 0..4 {
            let mut v = base.clone();
            match edit {
                0 => v.message = b"signeD".as_slice().into(),
                1 => v.signature = base.signature.iter().rev().copied().collect::<Vec<u8>>().into(),
                2 => v.spki = b"x".as_slice().into(),
                _ => v.digest = HashAlgorithm::Sha256,
            }
            variants.push(v.fingerprint());
        }
        variants.push(base.fingerprint());
        variants.sort_unstable();
        variants.dedup();
        assert_eq!(variants.len(), 5);
    }
}
