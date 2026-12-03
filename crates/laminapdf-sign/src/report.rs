//! What validation says of each signature ([ADR 0020] §8): never a boolean. Integrity, the
//! cryptography, trust, revocation, coverage, modifications and time are separate answers, so a
//! caller can show "the signature is intact, but nobody you trust vouches for the signer" and
//! "valid, but the file changed afterwards" as what they are.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md

use laminapdf_model::FieldId;
use laminapdf_save::SignatureKind;

use crate::verify::HashAlgorithm;

/// Which signature format a signature dictionary declares (`/SubFilter`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureFormat {
    /// `ETSI.CAdES.detached`: PAdES.
    Pades,
    /// `adbe.pkcs7.detached`: CMS with a signing time.
    Pkcs7Detached,
    /// `ETSI.RFC3161`: a document timestamp.
    DocumentTimestamp,
    /// `adbe.pkcs7.sha1` or `adbe.x509.rsa_sha1`: deprecated, read but not checked.
    Deprecated,
    /// Any other sub-filter, or none.
    Unknown,
}

impl SignatureFormat {
    /// Every format.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [
        Self::Pades,
        Self::Pkcs7Detached,
        Self::DocumentTimestamp,
        Self::Deprecated,
        Self::Unknown,
    ];

    /// The name the bindings use: `pades`, `pkcs7Detached`, `documentTimestamp`, `deprecated` or
    /// `unknown`. The match is exhaustive, so a new format can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pades => "pades",
            Self::Pkcs7Detached => "pkcs7Detached",
            Self::DocumentTimestamp => "documentTimestamp",
            Self::Deprecated => "deprecated",
            Self::Unknown => "unknown",
        }
    }
}

/// Whether the file's bytes are the ones the signature covers.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureIntegrity {
    /// The digest of the signed byte ranges is the one the signature holds.
    Intact,
    /// The signed bytes changed, or the signature isn't over them: the reason is
    /// `digest mismatch` for a changed byte.
    Broken(&'static str),
    /// The signature dictionary, its `/ByteRange` or `/Contents` breaks a structural rule
    /// (code `signature-malformed`). Never valid.
    Malformed(&'static str),
    /// Not decided: the signature uses an algorithm this validator does not accept (code
    /// `signature-algorithm-unsupported`).
    Unchecked(&'static str),
    /// Not looked at: the document has more signatures than one validation reads.
    NotChecked(&'static str),
}

/// Whether the CMS signature verifies.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CryptoVerdict {
    /// The signer's key made this signature, with this digest.
    Valid {
        /// The digest of the signed bytes.
        digest: HashAlgorithm,
    },
    /// It did not, or the signed attributes contradict the signature.
    Invalid(&'static str),
    /// An algorithm, curve or key this validator does not accept (code
    /// `signature-algorithm-unsupported`), never reported as valid.
    Unsupported(&'static str),
    /// Not reached: the structure was malformed.
    NotChecked,
}

/// Whether someone the caller trusts vouches for the signer.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureTrust {
    /// A chain of valid certificates leads to an anchor; `source` names where the anchor came from
    /// (the operating system, the bundled EU list, a user's own).
    Trusted {
        /// The anchor's source, as the caller named it.
        source: String,
    },
    /// No chain leads to an anchor: the reason says why (no anchors given, a self-signed
    /// certificate, an unknown issuer, a certificate that may not issue). With an empty trust
    /// store this is always the answer.
    Untrusted(&'static str),
    /// A chain exists, but a certificate on it was not valid at the time checked.
    Expired,
    /// A certificate on the chain was revoked at or before the time checked.
    Revoked,
    /// The chain could not be judged (an algorithm that cannot be checked).
    Unknown(&'static str),
    /// Not reached: there is no signer certificate to follow.
    NotChecked,
}

/// What revocation data says of a certificate.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RevocationStatus {
    /// No OCSP response or CRL was given that covers it.
    NotChecked,
    /// A response says it is not revoked.
    Good,
    /// A response or list says it was revoked, at this time (seconds since the epoch) when known.
    Revoked {
        /// When, seconds since 1970-01-01T00:00:00Z.
        at: Option<i64>,
    },
    /// A response says the responder does not know it.
    Unknown,
}

/// How much of the file the signature covers.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureCoverage {
    /// Every byte of the file.
    WholeFile,
    /// Up to the end of an earlier revision; this many bytes follow it.
    EarlierRevision {
        /// The bytes after the signed revision.
        uncovered_bytes: u64,
    },
    /// Not decided: the structure was malformed.
    NotChecked,
}

/// What changed after the signature, classified ([`crate::diff_revisions`] lists each change).
/// `NotChecked` is for a signature the validator did not read; a signature it read is never
/// `NotChecked`, and a file it could not bound is `Other`, never `None`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModificationLevel {
    /// Not analysed.
    NotChecked,
    /// Nothing changed in what the file shows or holds: no bytes follow the signed ones, or the
    /// ones that do change nothing.
    None,
    /// Only `/DSS` validation data and document timestamps were added, or the document's
    /// metadata (`/Info`, XMP, the catalog's `/Version`) written: allowed at every certification
    /// level, `/P 1` included.
    PermittedLtv,
    /// Forms were filled in or signed, within what the certification and the locks allow.
    FormFill,
    /// Annotations were added, changed or removed, within what the certification allows.
    Annotations,
    /// Anything else, or anything the certification or a lock forbids: suspicious. The findings
    /// say what, by object.
    Other(Vec<crate::RevisionChange>),
}

/// When the signature was made.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SigningTime {
    /// None known.
    Unknown,
    /// The signer's own clock (`/M`, or a CMS signing time), seconds since the epoch: anyone can
    /// set it, so it proves nothing.
    Claimed {
        /// Seconds since 1970-01-01T00:00:00Z.
        unix: i64,
    },
    /// A timestamp authority that the supplied anchors trust says the signature existed then.
    Timestamp {
        /// Seconds since 1970-01-01T00:00:00Z.
        unix: i64,
        /// The authority's name.
        authority: String,
    },
}

/// A certificate, for the certificate viewer.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CertificateInfo {
    /// The subject name, `CN=…, O=…`.
    pub subject: String,
    /// The issuer name.
    pub issuer: String,
    /// The serial number, hex.
    pub serial: String,
    /// Start of validity, seconds since the epoch.
    pub not_before: i64,
    /// End of validity, seconds since the epoch.
    pub not_after: i64,
    /// The public key: `RSA 2048`, `ECDSA P-256`, `Ed25519` or `other`.
    pub key: String,
    /// The key usages the certificate states: `digitalSignature`, `nonRepudiation`, …
    pub key_usage: Vec<&'static str>,
    /// The extended key usages, as dotted OIDs.
    pub extended_key_usage: Vec<String>,
    /// SHA-256 of the certificate, hex.
    pub fingerprint: String,
    /// The certificate, DER: to export it, or to add it to the trust anchors.
    pub der: Vec<u8>,
    /// Whether the certificate says it is a CA.
    pub ca: bool,
    /// Where the issuer answers OCSP queries, for the edge that fetches them.
    pub ocsp_urls: Vec<String>,
    /// Where the issuer publishes its revocation list.
    pub crl_urls: Vec<String>,
    /// What revocation data says of it.
    pub revocation: RevocationStatus,
}

/// The signer and the chain behind them.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignerInfo {
    /// The signer's certificate.
    pub certificate: CertificateInfo,
    /// The certificates from the signer's up to the anchor that was reached (the anchor
    /// included), or the ones the file carries when none was.
    pub chain: Vec<CertificateInfo>,
}

/// What validation found for one signature.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignatureReport {
    /// The signature field that holds it, when it has one.
    pub field: Option<FieldId>,
    /// The field's name (its partial names joined by dots), when readable.
    pub field_name: Option<String>,
    /// An approval, a certification, a document timestamp or a usage-rights signature.
    pub kind: SignatureKind,
    /// The format its `/SubFilter` declares.
    pub format: SignatureFormat,
    /// Whether the signed bytes are the file's.
    pub integrity: SignatureIntegrity,
    /// Whether the signature verifies.
    pub cryptography: CryptoVerdict,
    /// Whether an anchor the caller named vouches for the signer.
    pub trust: SignatureTrust,
    /// What revocation data says of the signer's certificate.
    pub revocation: RevocationStatus,
    /// How much of the file it covers.
    pub coverage: SignatureCoverage,
    /// What changed after it.
    pub modifications: ModificationLevel,
    /// When it was made, and who says so.
    pub time: SigningTime,
    /// Who signed.
    pub signer: Option<SignerInfo>,
    /// The `/Reason`, `/Location`, `/ContactInfo` and `/Name` the dictionary states: claims the
    /// signer made about themselves.
    pub claims: SignatureClaims,
    /// Things worth a user's attention that do not fail the signature: a weak digest, a missing
    /// PAdES attribute, a timestamp that could not be trusted.
    pub warnings: Vec<&'static str>,
}

impl SignatureReport {
    /// Whether the signature is intact and cryptographically valid: it says nothing of who the
    /// signer is (see [`SignatureReport::trust`]) or of what changed after it.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        matches!(self.integrity, SignatureIntegrity::Intact) && matches!(self.cryptography, CryptoVerdict::Valid { .. })
    }

    /// The error code that names why validation could not read or accept the signature:
    /// `signature-malformed` or `signature-algorithm-unsupported`; `None` for a signature that was
    /// read and judged.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn code(&self) -> Option<&'static str> {
        match (&self.integrity, &self.cryptography) {
            (SignatureIntegrity::Malformed(_), _) => Some("signature-malformed"),
            (SignatureIntegrity::Unchecked(_), _) | (_, CryptoVerdict::Unsupported(_)) => {
                Some("signature-algorithm-unsupported")
            }
            _ => None,
        }
    }
}

/// What the signer wrote in the signature dictionary about themselves.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignatureClaims {
    /// `/Name`.
    pub name: Option<String>,
    /// `/Reason`.
    pub reason: Option<String>,
    /// `/Location`.
    pub location: Option<String>,
    /// `/ContactInfo`.
    pub contact_info: Option<String>,
}

/// An anchor the caller trusts, and where it came from.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TrustAnchor {
    /// Where the anchor comes from, shown with a `Trusted` result: `operating system`, `EU
    /// Trusted List`, `added by the user`.
    pub source: String,
    /// The certificate, DER.
    pub certificate: Vec<u8>,
}

impl TrustAnchor {
    /// An anchor.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(source: impl Into<String>, certificate: Vec<u8>) -> Self {
        Self {
            source: source.into(),
            certificate,
        }
    }
}

/// OCSP responses and CRLs the edge fetched or read from the file's DSS; validation never
/// fetches.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RevocationData {
    /// `OCSPResponse`s, DER.
    pub ocsp: Vec<Vec<u8>>,
    /// `CertificateList`s, DER.
    pub crls: Vec<Vec<u8>>,
}

impl RevocationData {
    /// Revocation data of these OCSP responses and CRLs, DER.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(ocsp: Vec<Vec<u8>>, crls: Vec<Vec<u8>>) -> Self {
        Self { ocsp, crls }
    }
}

/// What validation takes besides the file: the time, the trust anchors and the extra data.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ValidateOptions {
    /// The time to judge certificates at when no trusted timestamp gives another, seconds since
    /// the epoch. No clock is read: the caller says what "now" is.
    pub now: i64,
    /// The trust anchors. With none, no signature is `Trusted`.
    pub anchors: Vec<TrustAnchor>,
    /// Further certificates, DER, to build chains with (intermediates the file lacks).
    pub certificates: Vec<Vec<u8>>,
    /// Revocation data, beyond what the file's DSS holds.
    pub revocation: RevocationData,
}

impl ValidateOptions {
    /// Options for validating at `now` (seconds since the epoch) against no anchors.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(now: i64) -> Self {
        Self {
            now,
            anchors: Vec::new(),
            certificates: Vec::new(),
            revocation: RevocationData {
                ocsp: Vec::new(),
                crls: Vec::new(),
            },
        }
    }

    /// For another time of validation.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_now(mut self, now: i64) -> Self {
        self.now = now;
        self
    }

    /// With these trust anchors.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_anchors(mut self, anchors: Vec<TrustAnchor>) -> Self {
        self.anchors = anchors;
        self
    }

    /// With these extra certificates for building chains.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_certificates(mut self, certificates: Vec<Vec<u8>>) -> Self {
        self.certificates = certificates;
        self
    }

    /// With this revocation data.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_revocation(mut self, revocation: RevocationData) -> Self {
        self.revocation = revocation;
        self
    }
}
