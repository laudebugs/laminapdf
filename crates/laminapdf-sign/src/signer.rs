//! [`Signer`]: the synchronous convenience over the two-phase flow, and [`sign_document`], which
//! runs the flow with one.

use laminapdf_ops::Document;

use crate::error::Result;
use crate::prepare::{adopt_signature, finish_signature, prepare_signature};

/// Something that holds a key and signs with it at once: a key in memory, a PKCS#12 import, a
/// test key. A key that answers late (a smart card with a PIN prompt, WebCrypto, a service)
/// does not implement this; the caller runs [`prepare_signature`] and [`finish_signature`]
/// around its own call ([ADR 0020] §3).
///
/// [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
///
/// Added in 0.7.0.
pub trait Signer {
    /// The certificates, DER: the signer's own first, then the chain it holds.
    fn certificates(&self) -> &[Vec<u8>];

    /// Signs `to_be_signed`, the DER of the signed attributes, hashing it with the digest of
    /// the signature's parameters: ECDSA as DER or as raw `r ‖ s`, RSA PKCS#1 v1.5 as is.
    ///
    /// # Errors
    /// [`SignError::Signer`](crate::SignError::Signer) when the key can't sign.
    fn sign(&self, to_be_signed: &[u8], digest: laminapdf_ops::DigestAlgorithm) -> Result<Vec<u8>>;
}

/// Signs `doc`'s pending [`Sign`](laminapdf_ops::Sign) with `signer` and makes the signed file
/// the document's base: prepare, sign, finish, adopt. Returns the signed file's bytes.
///
/// # Errors
/// What [`prepare_signature`], [`Signer::sign`], [`finish_signature`] and [`adopt_signature`]
/// return.
///
/// Added in 0.7.0.
pub fn sign_document(doc: &mut Document, signer: &dyn Signer) -> Result<Vec<u8>> {
    let prepared = prepare_signature(doc, signer.certificates())?;
    let value = signer.sign(prepared.to_be_signed(), prepared.digest_algorithm())?;
    let file = finish_signature(prepared, &value)?;
    adopt_signature(doc, file.clone())?;
    Ok(file)
}
