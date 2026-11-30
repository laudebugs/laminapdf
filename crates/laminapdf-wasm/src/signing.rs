//! Signing across the boundary ([E10 plan §2.4]): `prepareSignature(certificates)` returns a
//! `WasmPreparedSignature` whose `toBeSigned()` a key (WebCrypto, a card, a service) signs, and
//! `finishSignature(prepared, signature)` injects the answer and returns the signed file. The
//! private key never enters this module. The `sign` op itself goes through `apply` like any
//! other.
//!
//! [E10 plan §2.4]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#24-the-two-phase-api-f11

use js_sys::{Array, Uint8Array};
use laminapdf::PreparedSignature;
use wasm_bindgen::prelude::*;

use crate::document::WasmDocument;
use crate::error::{JsResult, invalid_argument, lamina_error};

/// A signature in the making: what the signer signs, and the file waiting for the answer. Made
/// by `prepareSignature`, spent by `finishSignature`.
#[wasm_bindgen]
pub struct WasmPreparedSignature {
    prepared: Option<PreparedSignature>,
}

impl WasmPreparedSignature {
    fn get(&self) -> JsResult<&PreparedSignature> {
        self.prepared
            .as_ref()
            .ok_or_else(|| invalid_argument("prepared", "the signature was finished already".to_owned(), Vec::new()))
    }
}

#[wasm_bindgen]
impl WasmPreparedSignature {
    /// The DER of the signed attributes: what the signer signs, hashing it with
    /// `digestAlgorithm()`.
    ///
    /// # Errors
    /// `invalid-argument` when the signature was finished.
    #[wasm_bindgen(js_name = toBeSigned, unchecked_return_type = "Uint8Array<ArrayBuffer>")]
    pub fn to_be_signed(&self) -> JsResult<Uint8Array> {
        Ok(Uint8Array::from(self.get()?.to_be_signed()))
    }

    /// The hash the signer applies: `sha256`, `sha384` or `sha512`.
    ///
    /// # Errors
    /// `invalid-argument` when the signature was finished.
    #[wasm_bindgen(js_name = digestAlgorithm, unchecked_return_type = "\"sha256\" | \"sha384\" | \"sha512\"")]
    pub fn digest_algorithm(&self) -> JsResult<String> {
        Ok(self.get()?.digest_algorithm().name().to_owned())
    }

    /// The signature algorithm the certificate's key calls for: `ecdsaP256`, `ecdsaP384` or
    /// `rsaPkcs1v15`.
    ///
    /// # Errors
    /// `invalid-argument` when the signature was finished.
    #[wasm_bindgen(js_name = algorithm, unchecked_return_type = "\"ecdsaP256\" | \"ecdsaP384\" | \"rsaPkcs1v15\"")]
    pub fn algorithm(&self) -> JsResult<String> {
        Ok(self.get()?.algorithm().name().to_owned())
    }

    /// The bytes of signature the file has room for.
    ///
    /// # Errors
    /// `invalid-argument` when the signature was finished.
    pub fn capacity(&self) -> JsResult<usize> {
        Ok(self.get()?.capacity())
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// Phase one of signing the pending `sign` op: the signing revision is made and hashed, and
    /// what the signer must sign comes back. `certificates` are DER `Uint8Array`s, the signer's
    /// own first.
    ///
    /// # Errors
    /// `invalid-op` when no `sign` op is pending, `sign-key-unsupported`,
    /// `would-invalidate-signatures` and the save's errors.
    #[wasm_bindgen(js_name = prepareSignature)]
    pub fn prepare_signature(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Uint8Array[]")] certificates: &Array,
    ) -> JsResult<WasmPreparedSignature> {
        let certificates: Vec<Vec<u8>> = certificates.iter().map(|c| Uint8Array::new(&c).to_vec()).collect();
        let prepared = self
            .shared()
            .borrow_mut()
            .prepare_signature(&certificates)
            .map_err(|e| lamina_error(&e))?;
        Ok(WasmPreparedSignature {
            prepared: Some(prepared),
        })
    }

    /// Phase two: builds the signature around `signature` (ECDSA as DER or the raw `r` and `s`
    /// WebCrypto returns; RSA as it is), writes it into the file and returns the signed bytes.
    /// The signed file becomes the document's saved file. The `prepared` value is spent, whether
    /// or not this succeeds: prepare again after an error.
    ///
    /// # Errors
    /// `sign-document-changed` when the document changed since `prepareSignature`,
    /// `sign-placeholder-too-small` (with `data.needed`: prepare again with a larger `reserve`),
    /// `sign-signer-failed` for a signature of the wrong shape.
    #[wasm_bindgen(js_name = finishSignature, unchecked_return_type = "Uint8Array<ArrayBuffer>")]
    pub fn finish_signature(&self, prepared: &mut WasmPreparedSignature, signature: &[u8]) -> JsResult<Uint8Array> {
        let value = prepared
            .prepared
            .take()
            .ok_or_else(|| invalid_argument("prepared", "the signature was finished already".to_owned(), Vec::new()))?;
        let signed = self
            .shared()
            .borrow_mut()
            .finish_signature(value, signature)
            .map_err(|e| lamina_error(&e))?;
        Ok(Uint8Array::from(signed.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use laminapdf::{DigestAlgorithm, SignatureAlgorithm};

    /// The unions this file declares for the generated types list every name the library has: a
    /// new digest or algorithm fails here until the unions (and the SDK's) name it.
    #[test]
    fn the_declared_unions_name_every_digest_and_algorithm() {
        let source = include_str!("signing.rs");
        for digest in DigestAlgorithm::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", digest.name())),
                "{}",
                digest.name()
            );
        }
        for algorithm in SignatureAlgorithm::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", algorithm.name())),
                "{}",
                algorithm.name()
            );
        }
    }
}
