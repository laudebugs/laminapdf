//! What the CMS needs from the signer's certificate: its issuer, serial number and key
//! algorithm. Read with the bounded DER reader; the certificate is never validated here.

use crate::asn1::{Element, children, read};
use crate::error::{Result, SignError};

/// The signature algorithm of a key ([ADR 0020] §2): what the certificate's public key is.
///
/// [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureAlgorithm {
    /// ECDSA over P-256.
    EcdsaP256,
    /// ECDSA over P-384.
    EcdsaP384,
    /// RSA PKCS#1 v1.5.
    RsaPkcs1v15,
}

impl SignatureAlgorithm {
    /// Every algorithm.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 3] = [Self::EcdsaP256, Self::EcdsaP384, Self::RsaPkcs1v15];

    /// The name the bindings use: `ecdsaP256`, `ecdsaP384` or `rsaPkcs1v15`. The match is
    /// exhaustive, so a new algorithm can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EcdsaP256 => "ecdsaP256",
            Self::EcdsaP384 => "ecdsaP384",
            Self::RsaPkcs1v15 => "rsaPkcs1v15",
        }
    }

    /// The most bytes a signature value takes, for sizing the placeholder.
    pub(crate) const fn max_signature_len(self) -> usize {
        match self {
            Self::EcdsaP256 => 72,
            Self::EcdsaP384 => 104,
            // RSA-4096.
            Self::RsaPkcs1v15 => 512,
        }
    }
}

/// What was read from the signer's certificate.
#[derive(Debug, Clone)]
pub(crate) struct Leaf {
    /// The issuer `Name`, whole.
    pub(crate) issuer: Vec<u8>,
    /// The serial number `INTEGER`, whole.
    pub(crate) serial: Vec<u8>,
    pub(crate) algorithm: SignatureAlgorithm,
    /// For an RSA key, the modulus's length in bytes (a PKCS#1 v1.5 signature is that long).
    pub(crate) modulus_len: usize,
}

const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];

const MALFORMED: SignError = SignError::KeyUnsupported("the signer's certificate is not a readable X.509 certificate");

/// The signature algorithm the key of the X.509 certificate `der` calls for, read with a bounded
/// DER reader: the certificate is not validated.
///
/// # Errors
/// [`SignError::KeyUnsupported`] for a certificate that doesn't parse or whose key isn't ECDSA
/// P-256, ECDSA P-384 or RSA.
///
/// Added in 0.7.0.
pub fn certificate_algorithm(der: &[u8]) -> Result<SignatureAlgorithm> {
    read_leaf(der).map(|leaf| leaf.algorithm)
}

/// Reads the leaf certificate `der`.
///
/// # Errors
/// As [`certificate_algorithm`].
pub(crate) fn read_leaf(der: &[u8]) -> Result<Leaf> {
    let (certificate, _) = read(der).filter(|(e, _)| e.tag == 0x30).ok_or(MALFORMED)?;
    let top = children(certificate.content).ok_or(MALFORMED)?;
    let tbs = top.first().filter(|e| e.tag == 0x30).ok_or(MALFORMED)?;
    let mut fields = children(tbs.content).ok_or(MALFORMED)?.into_iter();
    let mut next = fields.next().ok_or(MALFORMED)?;
    // The optional [0] version.
    if next.tag == 0xa0 {
        next = fields.next().ok_or(MALFORMED)?;
    }
    let serial = next;
    let _signature_algorithm = fields.next().ok_or(MALFORMED)?;
    let issuer = fields.next().ok_or(MALFORMED)?;
    let _validity = fields.next().ok_or(MALFORMED)?;
    let _subject = fields.next().ok_or(MALFORMED)?;
    let spki = fields.next().ok_or(MALFORMED)?;
    if serial.tag != 0x02 || issuer.tag != 0x30 || spki.tag != 0x30 {
        return Err(MALFORMED);
    }
    let algorithm = key_algorithm(&spki)?;
    let modulus_len = if algorithm == SignatureAlgorithm::RsaPkcs1v15 {
        modulus_len(&spki).ok_or(MALFORMED)?
    } else {
        0
    };
    Ok(Leaf {
        issuer: issuer.whole.to_vec(),
        serial: serial.whole.to_vec(),
        algorithm,
        modulus_len,
    })
}

/// The length in bytes of the modulus of the RSA key in `spki`: the first INTEGER of the
/// `RSAPublicKey` in its BIT STRING, without its sign octet.
fn modulus_len(spki: &Element<'_>) -> Option<usize> {
    let parts = children(spki.content)?;
    let bits = parts.get(1).filter(|e| e.tag == 0x03)?;
    let key = bits.content.get(1..)?;
    let (outer, _) = read(key).filter(|(e, _)| e.tag == 0x30)?;
    let first = children(outer.content)?.into_iter().next().filter(|e| e.tag == 0x02)?;
    let digits = first.content.strip_prefix(&[0]).unwrap_or(first.content);
    (!digits.is_empty()).then_some(digits.len())
}

fn key_algorithm(spki: &Element<'_>) -> Result<SignatureAlgorithm> {
    let parts = children(spki.content).ok_or(MALFORMED)?;
    let algorithm = parts.first().filter(|e| e.tag == 0x30).ok_or(MALFORMED)?;
    let mut ids = children(algorithm.content).ok_or(MALFORMED)?.into_iter();
    let key = ids.next().filter(|e| e.tag == 0x06).ok_or(MALFORMED)?;
    if key.content == RSA_ENCRYPTION {
        return Ok(SignatureAlgorithm::RsaPkcs1v15);
    }
    if key.content != EC_PUBLIC_KEY {
        return Err(SignError::KeyUnsupported("only ECDSA and RSA keys sign"));
    }
    match ids.next().filter(|e| e.tag == 0x06).map(|e| e.content) {
        Some(P256) => Ok(SignatureAlgorithm::EcdsaP256),
        Some(P384) => Ok(SignatureAlgorithm::EcdsaP384),
        _ => Err(SignError::KeyUnsupported("only the P-256 and P-384 curves sign")),
    }
}
