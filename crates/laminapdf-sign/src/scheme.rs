//! Which digest and signature scheme an algorithm identifier names, and whether it fits the key.
//! The one place the validator matches algorithm OIDs, so an unknown one is an error and never a
//! default (ADR 0020 §2: anything outside the accepted set is `unsupported`, not valid).

use crate::asn1::{parts, small_integer, whole};
use crate::verify::{HashAlgorithm, VerifyScheme};
use crate::x509::{AlgorithmId, KeyKind};

const SHA1: &[u8] = &[0x2b, 0x0e, 0x03, 0x02, 0x1a];
const SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
const SHA384: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02];
const SHA512: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03];
const RSA_PSS: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0a];
const MGF1: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x08];
const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const ED25519: &[u8] = &[0x2b, 0x65, 0x70];
const UNSUPPORTED: &str = "the signature algorithm is not RSA PKCS#1 v1.5 or RSA-PSS, ECDSA or Ed25519";
/// The most RSA modulus a validator checks, in bits: a larger key costs more time than any
/// signature is worth.
const MAX_RSA_BITS: usize = 8192;
/// The least RSA modulus it accepts, in bits.
const MIN_RSA_BITS: usize = 1024;

/// The hash an algorithm identifier names.
pub(crate) fn hash(algorithm: &AlgorithmId<'_>) -> Option<HashAlgorithm> {
    hash_oid(algorithm.oid)
}

fn hash_oid(oid: &[u8]) -> Option<HashAlgorithm> {
    match oid {
        SHA1 => Some(HashAlgorithm::Sha1),
        SHA256 => Some(HashAlgorithm::Sha256),
        SHA384 => Some(HashAlgorithm::Sha384),
        SHA512 => Some(HashAlgorithm::Sha512),
        _ => None,
    }
}

/// The scheme and digest a `signatureAlgorithm` names; `digest` is the `SignerInfo`'s digest
/// algorithm, which the bare key algorithms (`rsaEncryption`, `ecPublicKey`) leave to.
pub(crate) fn scheme(
    algorithm: &AlgorithmId<'_>,
    digest: HashAlgorithm,
) -> Result<(VerifyScheme, HashAlgorithm), &'static str> {
    match algorithm.oid {
        // 1.2.840.113549.1.1.x: rsaEncryption, sha1/256/384/512WithRSAEncryption, RSASSA-PSS.
        [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, last] => match last {
            0x01 => Ok((VerifyScheme::RsaPkcs1v15, digest)),
            0x05 => Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha1)),
            0x0b => Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha256)),
            0x0c => Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha384)),
            0x0d => Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha512)),
            0x0a => pss(algorithm),
            _ => Err(UNSUPPORTED),
        },
        EC_PUBLIC_KEY => Ok((VerifyScheme::Ecdsa, digest)),
        // ecdsa-with-SHA1, -SHA256, -SHA384, -SHA512.
        [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x01] => Ok((VerifyScheme::Ecdsa, HashAlgorithm::Sha1)),
        [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02] => Ok((VerifyScheme::Ecdsa, HashAlgorithm::Sha256)),
        [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03] => Ok((VerifyScheme::Ecdsa, HashAlgorithm::Sha384)),
        [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x04] => Ok((VerifyScheme::Ecdsa, HashAlgorithm::Sha512)),
        ED25519 => Ok((VerifyScheme::Ed25519, digest)),
        _ => Err(UNSUPPORTED),
    }
}

/// `RSASSA-PSS-params` (RFC 4055 §3.1): the hash, MGF1 over the same hash, and the salt length
/// (20 when absent), with the defaults SHA-1 when the hash is.
fn pss(algorithm: &AlgorithmId<'_>) -> Result<(VerifyScheme, HashAlgorithm), &'static str> {
    const REFUSED: &str = "the RSA-PSS parameters are not ones this validator accepts";
    if algorithm.oid != RSA_PSS {
        return Err(REFUSED);
    }
    let mut hash_algorithm = HashAlgorithm::Sha1;
    let mut mgf_hash = HashAlgorithm::Sha1;
    let mut salt_len = 20usize;
    if let Some(params) = algorithm.parameters {
        for field in parts(&params, 0x30).ok_or(REFUSED)? {
            let inner = whole(field.content, false);
            match (field.tag, inner) {
                (0xa0, Some(id)) => {
                    hash_algorithm = crate::x509::algorithm_id(&id).and_then(|a| hash(&a)).ok_or(REFUSED)?;
                }
                (0xa1, Some(id)) => {
                    let mgf = crate::x509::algorithm_id(&id)
                        .filter(|a| a.oid == MGF1)
                        .ok_or(REFUSED)?;
                    let inner = mgf.parameters.ok_or(REFUSED)?;
                    mgf_hash = crate::x509::algorithm_id(&inner)
                        .and_then(|a| hash(&a))
                        .ok_or(REFUSED)?;
                }
                (0xa2, Some(n)) => {
                    salt_len = usize::try_from(small_integer(&n).ok_or(REFUSED)?).map_err(|_| REFUSED)?;
                }
                (0xa3, Some(n)) if small_integer(&n) == Some(1) => {}
                _ => return Err(REFUSED),
            }
        }
    }
    if hash_algorithm != mgf_hash || salt_len > 1024 {
        return Err(REFUSED);
    }
    Ok((VerifyScheme::RsaPss { salt_len }, hash_algorithm))
}

/// Whether `key` can make a signature of `scheme`, and is one this validator accepts: RSA of
/// 1024 to 8192 bits, P-256, P-384 and Ed25519.
pub(crate) fn key_fits(key: KeyKind, scheme: VerifyScheme) -> Result<(), &'static str> {
    match (key, scheme) {
        (KeyKind::Rsa(bits), VerifyScheme::RsaPkcs1v15 | VerifyScheme::RsaPss { .. }) => {
            if (MIN_RSA_BITS..=MAX_RSA_BITS).contains(&bits) {
                Ok(())
            } else {
                Err("the RSA key's size is outside 1024 to 8192 bits")
            }
        }
        (KeyKind::EcP256 | KeyKind::EcP384, VerifyScheme::Ecdsa) | (KeyKind::Ed25519, VerifyScheme::Ed25519) => Ok(()),
        (KeyKind::Other, _) => Err("the signer's key is not RSA, ECDSA over P-256 or P-384, or Ed25519"),
        _ => Err("the signature algorithm does not belong to the signer's key"),
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]
    use super::*;
    use crate::asn1::{oid, sequence};
    use crate::x509::algorithm_id;

    fn id(content: &[u8]) -> Vec<u8> {
        sequence([oid(content).as_slice()])
    }

    #[test]
    fn the_accepted_algorithms_map_and_the_rest_do_not() {
        let check = |content: &[u8]| {
            let der = id(content);
            let element = crate::asn1::read(&der).unwrap().0;
            scheme(&algorithm_id(&element).unwrap(), HashAlgorithm::Sha384)
        };
        assert_eq!(
            check(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]),
            Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha256))
        );
        assert_eq!(
            check(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]),
            Ok((VerifyScheme::RsaPkcs1v15, HashAlgorithm::Sha384)),
            "a bare key algorithm takes the signer's digest"
        );
        assert_eq!(
            check(&[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x04]),
            Ok((VerifyScheme::Ecdsa, HashAlgorithm::Sha512))
        );
        assert!(
            check(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x04]).is_err(),
            "md5WithRSA"
        );
        assert!(check(&[0x2a, 0x03]).is_err());
    }

    #[test]
    fn a_key_must_belong_to_its_scheme() {
        assert!(key_fits(KeyKind::Rsa(2048), VerifyScheme::RsaPkcs1v15).is_ok());
        assert!(key_fits(KeyKind::Rsa(512), VerifyScheme::RsaPkcs1v15).is_err());
        assert!(key_fits(KeyKind::EcP256, VerifyScheme::RsaPkcs1v15).is_err());
        assert!(key_fits(KeyKind::Other, VerifyScheme::Ecdsa).is_err());
    }
}
