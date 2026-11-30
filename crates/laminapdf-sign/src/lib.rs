//! PAdES B-B signatures for PDFs ([ADR 0020]): a signature field's dictionary with a fixed-size
//! `/Contents` and a `/ByteRange` over everything else, the CMS `SignedData` around a signature
//! value that someone else made, and the two-phase flow that joins them. Private keys never
//! enter this crate: [`prepare_signature`] returns the bytes to sign, a smart card, WebCrypto or
//! a service signs them, and [`finish_signature`] injects the answer.
//!
//! ```no_run
//! use laminapdf_ops::{Document, Origin, Sign, SignParams};
//!
//! # fn demo(bytes: Vec<u8>, certificate: Vec<u8>, sign_elsewhere: impl Fn(&[u8]) -> Vec<u8>)
//! #     -> Result<(), Box<dyn std::error::Error>> {
//! let mut doc = Document::open(bytes, Default::default())?;
//! let when: laminapdf_model::PdfDate = "D:20261130120000Z".parse()?;
//! let page = doc.pages()?.get(0).map(|p| p.id().clone()).ok_or("no page")?;
//! let rect = laminapdf_model::UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
//! doc.apply_all(Origin::Local, [Sign::new_field(page, rect, "Signature1", SignParams::new(when)).into()])?;
//!
//! // Phase one: the revision, its digest and the bytes to sign.
//! let prepared = laminapdf_sign::prepare_signature(&mut doc, &[certificate])?;
//! // A smart card, WebCrypto or a service signs them; the key never reaches this crate.
//! let value = sign_elsewhere(prepared.to_be_signed());
//! // Phase two: the CMS goes into the placeholder, and the signed file becomes the base. A
//! // document edited since phase one is refused (`sign-document-changed`).
//! let signed = laminapdf_sign::finish_and_adopt(&mut doc, prepared, &value)?;
//! # Ok(()) }
//! ```
//!
//! * [`prepare_signature`]: plans the save (a rewrite first when the base needs one, a refusal
//!   when a certification or lock forbids the signature), assembles the signing revision in
//!   memory, hashes its byte ranges and builds the signed attributes: content type, message
//!   digest and `signing-certificate-v2` for PAdES; a signing time instead for
//!   `adbe.pkcs7.detached`.
//! * [`finish_signature`] (for a file made apart from a document) and [`finish_and_adopt`] (for the document): builds the `SignedData` from the signer's value (ECDSA as DER or the
//!   raw `r ‖ s` WebCrypto returns), checks it fits, and writes it as hex into the placeholder.
//!   `SignError::PlaceholderTooSmall` carries the size to reserve on a second prepare.
//! * [`Signer`] and [`sign_document`]: the one-call form for keys that answer at once.
//!
//! This crate is part of Lamina PDF's pure core: bytes in, bytes out, no network, clock, file
//! system or key store ([ADR 0001]); times come from the op's `claimed_time`.
//!
//! [ADR 0001]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0001-portability-and-core-boundaries.md
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
#![forbid(unsafe_code)]

mod asn1;
mod cert;
mod chain;
mod check;
mod cms;
mod error;
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod exercise;
mod inspect;
mod prepare;
mod report;
mod revdiff;
mod revocation;
mod scheme;
mod signed_data;
mod signer;
#[cfg(feature = "software-signer")]
mod software;
mod structure;
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod test_support;
#[cfg(test)]
mod timestamp_tests;
mod validate;
mod verify;
mod x509;

pub use cert::{SignatureAlgorithm, certificate_algorithm};
pub use cms::ecdsa_signature_to_der;
pub use error::{Result, SignError};
pub use prepare::{PreparedSignature, finish_and_adopt, finish_signature, prepare_signature};
pub use report::{
    CertificateInfo, CryptoVerdict, ModificationLevel, RevocationData, RevocationStatus, SignatureClaims,
    SignatureCoverage, SignatureFormat, SignatureIntegrity, SignatureReport, SignatureTrust, SignerInfo, SigningTime,
    TrustAnchor, ValidateOptions,
};
pub use revdiff::{AttackPattern, ChangeClass, ChangeReason, RevisionChange};
pub use signer::{Signer, sign_document};
#[cfg(feature = "software-signer")]
pub use software::SoftwareSigner;
pub use validate::{
    collect_checks, diff_revisions, signature_revision, signature_revision_bytes, signature_signer, validate_signatures,
};
#[cfg(feature = "software-verifier")]
pub use verify::SoftwareVerifier;
pub use verify::{
    HashAlgorithm, RecordingVerifier, ReplayVerifier, SignatureVerifier, VerifyOutcome, VerifyRequest, VerifyScheme,
};
