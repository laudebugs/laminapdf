//! [`SoftwareSigner`]: a [`Signer`] for an ECDSA key held in memory (PKCS#8, P-256 or P-384).
//! The key is wiped when the signer drops (RustCrypto's signing keys zeroize on drop), and never
//! reaches an error message. RSA keys are not read here (ADR 0020 §7: the `rsa` crate carries
//! RUSTSEC-2023-0071); keys in OS stores and cards sign through the two-phase API instead.

use laminapdf_ops::DigestAlgorithm;
use p256::pkcs8::DecodePrivateKey;
use signature::hazmat::PrehashSigner;

use crate::cms::hash;
use crate::error::{Result, SignError};
use crate::signer::Signer;

enum Key {
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

/// Signs with an ECDSA key it holds. Build one from a PKCS#8 `PrivateKeyInfo` in DER and the
/// signer's certificates (the signer's own first).
///
/// Added in 0.7.0.
pub struct SoftwareSigner {
    key: Key,
    certificates: Vec<Vec<u8>>,
}

impl core::fmt::Debug for SoftwareSigner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SoftwareSigner")
            .field("certificates", &self.certificates.len())
            .finish_non_exhaustive()
    }
}

impl SoftwareSigner {
    /// A signer for the PKCS#8 key `pkcs8` (DER) with `certificates`.
    ///
    /// # Errors
    /// [`SignError::KeyUnsupported`] for a key that isn't an unencrypted ECDSA P-256 or P-384
    /// PKCS#8 key; the message never quotes the key.
    ///
    /// Added in 0.7.0.
    pub fn from_pkcs8_der(pkcs8: &[u8], certificates: Vec<Vec<u8>>) -> Result<Self> {
        let key = p256::ecdsa::SigningKey::from_pkcs8_der(pkcs8)
            .map(Key::P256)
            .or_else(|_| p384::ecdsa::SigningKey::from_pkcs8_der(pkcs8).map(Key::P384))
            .map_err(|_| SignError::KeyUnsupported("the software signer reads ECDSA P-256 and P-384 PKCS#8 keys"))?;
        Ok(Self { key, certificates })
    }
}

impl Signer for SoftwareSigner {
    fn certificates(&self) -> &[Vec<u8>] {
        &self.certificates
    }

    fn sign(&self, to_be_signed: &[u8], digest: DigestAlgorithm) -> Result<Vec<u8>> {
        let prehash = hash(digest, to_be_signed)?;
        let failed = |_| SignError::Signer("the key could not sign");
        match &self.key {
            Key::P256(key) => {
                let signature: p256::ecdsa::Signature = key.sign_prehash(&prehash).map_err(failed)?;
                Ok(signature.to_der().as_bytes().to_vec())
            }
            Key::P384(key) => {
                let signature: p384::ecdsa::Signature = key.sign_prehash(&prehash).map_err(failed)?;
                Ok(signature.to_der().as_bytes().to_vec())
            }
        }
    }
}
