//! Signing a document in two phases ([ADR 0020] §3, [E10 plan §2.4]): [`Document::prepare_signature`]
//! returns the bytes for a signer to sign, [`Document::finish_signature`] injects what the signer
//! made, and [`Document::sign`] does both for a [`Signer`] that answers at once. The signature
//! itself is requested by a [`Sign`](crate::Sign) op, which names the field and says what the
//! signature states.
//!
//! The private key never reaches the library: a smart card, WebCrypto or a service signs the bytes
//! `prepare_signature` returns, wherever it runs.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
//! [E10 plan §2.4]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#24-the-two-phase-api-f11

use laminapdf_sign::{PreparedSignature, Signer};

use crate::document::Document;
use crate::error::Result;

impl Document {
    /// Phase one: makes the signing revision for the pending [`Sign`](crate::Sign) op, hashes
    /// it and returns what the signer must sign ([`PreparedSignature::to_be_signed`], hashed
    /// with [`PreparedSignature::digest_algorithm`]). `certificates` are DER, the signer's own
    /// first and then the chain it holds.
    ///
    /// The save is planned first, as [`Document::save`] does: a repaired base is rewritten and
    /// the signature goes on top as an incremental revision, and a certification or lock that
    /// forbids the signature refuses it before anything is made. The returned value holds the
    /// file as it stood, so it can wait for a signer that takes minutes, but the document must
    /// not change meanwhile.
    ///
    /// # Errors
    /// `invalid-op` when no `Sign` op is pending; `sign-key-unsupported` for a certificate that
    /// isn't an ECDSA P-256, ECDSA P-384 or RSA one; `would-invalidate-signatures` when the
    /// document's certification or locks forbid it; the save's errors.
    ///
    /// Added in 0.7.0.
    pub fn prepare_signature(&mut self, certificates: &[Vec<u8>]) -> Result<PreparedSignature> {
        let prepared = laminapdf_sign::prepare_signature(&mut self.inner, certificates);
        // A rewrite before the signature rebases the document, even when the signing then fails.
        self.bump();
        Ok(prepared?)
    }

    /// Phase two: builds the signature around `signature`, which the signer made of
    /// [`PreparedSignature::to_be_signed`] (ECDSA as DER or the raw `r` and `s`, RSA as it is),
    /// and writes it into the file. The signed file becomes the document's saved file and the
    /// signing request is done; returns the signed bytes. Signing is a barrier: the undo history
    /// is cleared.
    ///
    /// The document must not change between the two calls: an edit, a save or another document
    /// is refused with `sign-document-changed` and nothing is written.
    ///
    /// # Errors
    /// `sign-document-changed` as above. `sign-placeholder-too-small` when the signature
    /// doesn't fit: prepare again with
    /// [`SignParams::with_reserve`](crate::SignParams::with_reserve) at the `needed` it reports.
    /// `sign-signer-failed` for a signature of the wrong shape. The document is unchanged.
    ///
    /// Added in 0.7.0.
    pub fn finish_signature(&mut self, prepared: PreparedSignature, signature: &[u8]) -> Result<Vec<u8>> {
        let signed = laminapdf_sign::finish_and_adopt(&mut self.inner, prepared, signature)?;
        self.bump();
        Ok(signed)
    }

    /// Signs the pending [`Sign`](crate::Sign) op with `signer`, a key that answers at once (a
    /// [`SoftwareSigner`](crate::SoftwareSigner)): [`Document::prepare_signature`], the
    /// signer's answer, and [`Document::finish_signature`]. Returns the signed bytes.
    ///
    /// # Errors
    /// As those two.
    ///
    /// Added in 0.7.0.
    pub fn sign(&mut self, signer: &dyn Signer) -> Result<Vec<u8>> {
        let prepared = self.prepare_signature(signer.certificates())?;
        let value = signer.sign(prepared.to_be_signed(), prepared.digest_algorithm())?;
        self.finish_signature(prepared, &value)
    }
}
