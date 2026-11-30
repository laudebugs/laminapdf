//! Checking signatures ([ADR 0020] §8, [E10 plan §2.3]): [`Document::validate_signatures`] says,
//! for each signature, whether the file is the one that was signed, whether the signature
//! verifies, whether anyone the caller trusts vouches for the signer, what revocation data says,
//! how much of the file it covers and when it was made. [`Document::signature_signer`] gives the
//! certificate viewer its data. Nothing is fetched and no clock is read: the caller supplies the
//! time, the trust anchors and any revocation data, and a [`SignatureVerifier`] that checks
//! signature values.
//!
//! A native caller passes a `SoftwareVerifier` (feature `software-verifier`). A browser module
//! has no curves or RSA code: [`Document::signature_checks`] lists the checks, the page runs them
//! with WebCrypto, and [`Document::validate_signatures`] runs again with a `ReplayVerifier`
//! holding the answers.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
//! [E10 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#23-reading-and-checking-f04-f07-f10

use laminapdf_model::FieldId;
use laminapdf_sign::{RevisionChange, SignatureReport, SignatureVerifier, SignerInfo, ValidateOptions, VerifyRequest};

use crate::OpenOptions;
use crate::document::Document;
use crate::error::Result;

impl Document {
    /// Validates every signature of the file as it was opened or last saved (pending edits are
    /// not part of what a signature covers): one report per signature, oldest first by
    /// where each signature's bytes end (the order of the revisions, not of the form's field tree). A signature that is malformed, tampered with or uses an algorithm
    /// that cannot be checked is reported as that and never as valid; trust is never assumed, so
    /// with no anchors in `options` no signature is `Trusted`.
    ///
    /// ```no_run
    /// # fn demo(doc: &laminapdf::Document, root: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
    /// use laminapdf::{SoftwareVerifier, TrustAnchor, ValidateOptions};
    ///
    /// // `now` is an input: the library reads no clock.
    /// let options = ValidateOptions::new(1_796_083_200)
    ///     .with_anchors(vec![TrustAnchor::new("added by the user", root)]);
    /// for report in doc.validate_signatures(&options, &SoftwareVerifier)? {
    ///     println!("{:?}: valid {}, trust {:?}", report.field_name, report.is_valid(), report.trust);
    /// }
    /// # Ok(()) }
    /// ```
    ///
    /// At most 512 signatures are read, the oldest 511 and the newest by revision (which covers the whole file);
    /// the ones between are listed with a `NotChecked` integrity ("newest" is by where a signature's
    /// bytes end). At most 32 OCSP responses and 32 CRLs, within 16 MiB, are read from `options`,
    /// all before any from the file's own `/DSS` (32 of each, 16 MiB), each with a work budget of
    /// its own; a CRL's list is walked entry by entry within it; items that are not valid responses take no room. Data left
    /// out never clears a certificate: only a revocation counts then. Each report's `warnings` say
    /// when data was left out or unread, or the file had to be repaired.
    ///
    /// # Errors
    /// The file's own errors when it cannot be read. A bad signature is a report, not an error.
    ///
    /// Added in 0.7.0.
    pub fn validate_signatures(
        &self,
        options: &ValidateOptions,
        verifier: &dyn SignatureVerifier,
    ) -> Result<Vec<SignatureReport>> {
        Ok(laminapdf_sign::validate_signatures(&self.inner, options, verifier)?)
    }

    /// Lists, in order, the signature checks [`Document::validate_signatures`] would ask of a
    /// verifier, for a caller that must run them elsewhere (WebCrypto answers asynchronously).
    /// The list depends on the document and `options`, never on an answer.
    ///
    /// # Errors
    /// As [`Document::validate_signatures`].
    ///
    /// Added in 0.7.0.
    pub fn signature_checks(&self, options: &ValidateOptions) -> Result<Vec<VerifyRequest>> {
        Ok(laminapdf_sign::collect_checks(&self.inner, options)?)
    }

    /// Who signed the signature in `field`: the signer's certificate and the chain behind it, for
    /// a certificate viewer.
    ///
    /// # Errors
    /// `invalid-op` when the document has no such signature; `signature-malformed` when its
    /// certificate cannot be read; the errors of [`Document::validate_signatures`].
    ///
    /// Added in 0.7.0.
    pub fn signature_signer(
        &self,
        field: &FieldId,
        options: &ValidateOptions,
        verifier: &dyn SignatureVerifier,
    ) -> Result<SignerInfo> {
        Ok(laminapdf_sign::signature_signer(&self.inner, field, options, verifier)?)
    }

    /// What changed after the signature in `field`, each change classified: allowed (`/DSS` data
    /// and document timestamps at every certification level, a form fill, a signature, an
    /// annotation) or not, with its reason and, for a known attack, its family. It is the list
    /// behind each report's `modifications`; it reads the file alone, with no verifier and no
    /// clock. Empty when nothing follows the signed bytes.
    ///
    /// # Errors
    /// `invalid-op` when the document has no signature in that field; the file's own errors.
    ///
    /// Added in 0.7.0.
    pub fn diff_revisions(&self, field: &FieldId) -> Result<Vec<RevisionChange>> {
        Ok(laminapdf_sign::diff_revisions(&self.inner, field)?)
    }

    /// The file as it stood when the signature in `field` was made: the bytes it covers, opened as
    /// a document of its own, for "Open signed version" and the compare view. Nothing about it
    /// is checked.
    ///
    /// # Errors
    /// `invalid-op` when the document has no signature in that field or the signature has no byte
    /// range; what opening the bytes returns.
    ///
    /// Added in 0.7.0.
    pub fn signature_revision(&self, field: &FieldId, options: OpenOptions) -> Result<Self> {
        Ok(Self::from(laminapdf_sign::signature_revision(
            &self.inner,
            field,
            options,
        )?))
    }

    /// The bytes of the file as it stood when the signature in `field` was made (what
    /// [`Document::signature_revision`] opens).
    ///
    /// # Errors
    /// As [`Document::signature_revision`].
    ///
    /// Added in 0.7.0.
    pub fn signature_revision_bytes(&self, field: &FieldId) -> Result<Vec<u8>> {
        Ok(laminapdf_sign::signature_revision_bytes(&self.inner, field)?)
    }
}
