//! The CMS `SignedData` of a detached PAdES B-B signature (RFC 5652, ETSI EN 319 142-1):
//! signed attributes (content type, message digest, signing-certificate-v2), the `SignerInfo`
//! around the signer's signature value, and the `ContentInfo` that goes into `/Contents`.

use laminapdf_model::PdfDate;
use laminapdf_ops::{DigestAlgorithm, SubFilter};
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::asn1::{self, null, octets, oid, sequence, set_of, tlv};
use crate::cert::{Leaf, SignatureAlgorithm};
use crate::error::{Result, SignError};

const ID_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
const ID_SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
const CONTENT_TYPE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
const MESSAGE_DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
const SIGNING_TIME: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x05];
const SIGNING_CERTIFICATE_V2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f];

/// What a digest names in the CMS: its OID, and the last arc of ecdsa-with-SHA2 and of
/// sha2WithRSAEncryption. The one place a digest is matched, so an unknown one is an error and
/// never SHA-256 by default.
struct Algo {
    oid: &'static [u8],
    ecdsa: u8,
    rsa: u8,
}

fn algo(digest: DigestAlgorithm) -> Result<Algo> {
    match digest {
        DigestAlgorithm::Sha256 => Ok(Algo {
            oid: &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01],
            ecdsa: 0x02,
            rsa: 0x0b,
        }),
        DigestAlgorithm::Sha384 => Ok(Algo {
            oid: &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02],
            ecdsa: 0x03,
            rsa: 0x0c,
        }),
        DigestAlgorithm::Sha512 => Ok(Algo {
            oid: &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03],
            ecdsa: 0x04,
            rsa: 0x0d,
        }),
        _ => Err(SignError::KeyUnsupported("this digest algorithm isn't supported")),
    }
}

/// The digest's `AlgorithmIdentifier`: OID only, no parameters (RFC 5754 §2).
fn digest_identifier(digest: DigestAlgorithm) -> Result<Vec<u8>> {
    Ok(sequence([oid(algo(digest)?.oid).as_slice()]))
}

/// The signature `AlgorithmIdentifier`: ecdsa-with-SHA2 (no parameters) or sha2WithRSAEncryption
/// (NULL parameters).
fn signature_identifier(algorithm: SignatureAlgorithm, digest: DigestAlgorithm) -> Result<Vec<u8>> {
    let Algo { ecdsa, rsa, .. } = algo(digest)?;
    Ok(match algorithm {
        SignatureAlgorithm::RsaPkcs1v15 => sequence([
            oid(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, rsa]).as_slice(),
            null().as_slice(),
        ]),
        _ => sequence([oid(&[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, ecdsa]).as_slice()]),
    })
}

/// The concatenation of `parts` hashed with `digest`.
///
/// # Errors
/// [`SignError::KeyUnsupported`] for a digest this crate doesn't know.
pub(crate) fn hash_parts(digest: DigestAlgorithm, parts: &[&[u8]]) -> Result<Vec<u8>> {
    algo(digest)?;
    Ok(match digest {
        DigestAlgorithm::Sha384 => parts
            .iter()
            .fold(Sha384::new(), Digest::chain_update)
            .finalize()
            .to_vec(),
        DigestAlgorithm::Sha512 => parts
            .iter()
            .fold(Sha512::new(), Digest::chain_update)
            .finalize()
            .to_vec(),
        _ => parts
            .iter()
            .fold(Sha256::new(), Digest::chain_update)
            .finalize()
            .to_vec(),
    })
}

/// `data` hashed with `digest`.
pub(crate) fn hash(digest: DigestAlgorithm, data: &[u8]) -> Result<Vec<u8>> {
    hash_parts(digest, &[data])
}

fn attribute(kind: &[u8], value: &[u8]) -> Vec<u8> {
    sequence([oid(kind).as_slice(), tlv(0x31, value).as_slice()])
}

/// The signing-certificate-v2 attribute value (RFC 5035): one `ESSCertIDv2` with the hash of the
/// certificate and its issuer and serial number. The hash algorithm is left out for SHA-256, its
/// DER default.
fn signing_certificate_v2(certificate: &[u8], leaf: &Leaf, digest: DigestAlgorithm) -> Result<Vec<u8>> {
    // GeneralNames holding one directoryName: [4] EXPLICIT Name.
    let issuer = tlv(0x30, &tlv(0xa4, &leaf.issuer));
    let issuer_serial = sequence([issuer.as_slice(), leaf.serial.as_slice()]);
    let cert_hash = octets(&hash(digest, certificate)?);
    let id = if digest == DigestAlgorithm::Sha256 {
        sequence([cert_hash.as_slice(), issuer_serial.as_slice()])
    } else {
        sequence([
            digest_identifier(digest)?.as_slice(),
            cert_hash.as_slice(),
            issuer_serial.as_slice(),
        ])
    };
    // SigningCertificateV2 ::= SEQUENCE { certs SEQUENCE OF ESSCertIDv2 }.
    Ok(sequence([sequence([id.as_slice()]).as_slice()]))
}

/// `date` as the `Time` of RFC 5652 §11.3: a `UTCTime` for 1950 to 2049, a `GeneralizedTime`
/// outside them, in UTC.
fn signing_time(date: &PdfDate) -> Vec<u8> {
    let (y, mo, d, h, mi, s) = to_utc(date);
    if (1950..2050).contains(&y) {
        tlv(
            0x17,
            format!("{:02}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z", y % 100).as_bytes(),
        )
    } else {
        tlv(0x18, format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z").as_bytes())
    }
}

/// `date` as seconds since 1970-01-01T00:00:00Z (a date without an offset is taken as UTC).
pub(crate) fn unix_seconds(date: &PdfDate) -> i64 {
    let (y, mo, d, h, mi, s) = to_utc(date);
    asn1::days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s
}

/// The fields of `date` moved to UTC by its offset (a date without one is taken as UTC).
fn to_utc(date: &PdfDate) -> (i64, i64, i64, i64, i64, i64) {
    let (year, month, day) = (i64::from(date.year()), i64::from(date.month()), i64::from(date.day()));
    // Days from civil (Howard Hinnant's algorithm), then minutes, then back.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let minutes = days * 1440 + i64::from(date.hour()) * 60 + i64::from(date.minute())
        - i64::from(date.utc_offset_minutes().unwrap_or(0));
    let days = minutes.div_euclid(1440);
    let rest = minutes.rem_euclid(1440);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rest / 60, rest % 60, i64::from(date.second()))
}

/// What a signature is built from, fixed at prepare time.
#[derive(Debug, Clone)]
pub(crate) struct Attributes {
    /// The signed attributes as a DER `SET OF`: what the signer signs.
    pub(crate) to_be_signed: Vec<u8>,
}

/// Builds the signed attributes for a signature over a file whose byte ranges hash to `message_digest`.
pub(crate) fn signed_attributes(
    message_digest: &[u8],
    certificate: &[u8],
    leaf: &Leaf,
    digest: DigestAlgorithm,
    subfilter: SubFilter,
    claimed_time: &PdfDate,
) -> Result<Attributes> {
    let mut attributes = vec![
        attribute(CONTENT_TYPE, &oid(ID_DATA)),
        attribute(MESSAGE_DIGEST, &octets(message_digest)),
    ];
    match subfilter {
        // PAdES carries the claimed time in `/M`, and no signing-time attribute.
        SubFilter::CadesDetached => attributes.push(attribute(
            SIGNING_CERTIFICATE_V2,
            &signing_certificate_v2(certificate, leaf, digest)?,
        )),
        _ => attributes.push(attribute(SIGNING_TIME, &signing_time(claimed_time))),
    }
    Ok(Attributes {
        to_be_signed: set_of(attributes),
    })
}

/// The group order of P-256, big-endian (SEC 2 §2.4.2).
const ORDER_P256: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xbc, 0xe6, 0xfa,
    0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51,
];
/// The group order of P-384, big-endian (SEC 2 §2.5.1).
const ORDER_P384: [u8; 48] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xc7, 0x63, 0x4d, 0x81, 0xf4, 0x37, 0x2d, 0xdf, 0x58, 0x1a, 0x0d, 0xb2, 0x48, 0xb0,
    0xa7, 0x7a, 0xec, 0xec, 0x19, 0x6a, 0xcc, 0xc5, 0x29, 0x73,
];

/// Whether the big-endian `n` (leading zeros dropped) is in `1..order`.
fn in_scalar_range(n: &[u8], order: &[u8]) -> bool {
    let skip = n.iter().take_while(|b| **b == 0).count();
    let n = n.get(skip..).unwrap_or_default();
    !n.is_empty() && n.len() <= order.len() && {
        let mut padded = vec![0u8; order.len() - n.len()];
        padded.extend_from_slice(n);
        padded.as_slice() < order
    }
}

/// `r` and `s` of a strict DER `Ecdsa-Sig-Value`: two minimal positive INTEGERs and nothing else,
/// which re-encode to the same bytes.
fn der_scalars(value: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (outer, rest) = asn1::read(value)?;
    if outer.tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let [r, s] = asn1::children(outer.content)?.try_into().ok()?;
    if r.tag != 0x02 || s.tag != 0x02 {
        return None;
    }
    let (r, s) = (r.content.to_vec(), s.content.to_vec());
    let again = sequence([asn1::unsigned(&r).as_slice(), asn1::unsigned(&s).as_slice()]);
    (again == value && r.first().is_some_and(|b| b & 0x80 == 0) && s.first().is_some_and(|b| b & 0x80 == 0))
        .then_some((r, s))
}

/// Converts an ECDSA signature value to DER `Ecdsa-Sig-Value`. A strict DER value (minimal
/// positive INTEGERs, nothing after, `r` and `s` between 1 and the group order) is kept; failing
/// that, a raw `r ‖ s` of twice the scalar length (WebCrypto's IEEE P1363 form) with both in
/// range is wrapped. DER is tried first, since a DER value can be as long as a raw one.
/// `finish_signature` does this itself; it is public for a signer that wants the DER of its own
/// answer.
///
/// # Errors
/// [`SignError::BadSignature`] for a value of neither form, and for an RSA `algorithm`.
///
/// Added in 0.7.0.
pub fn ecdsa_signature_to_der(algorithm: SignatureAlgorithm, value: &[u8]) -> Result<Vec<u8>> {
    let (scalar, order): (usize, &[u8]) = match algorithm {
        SignatureAlgorithm::EcdsaP256 => (32, &ORDER_P256),
        SignatureAlgorithm::EcdsaP384 => (48, &ORDER_P384),
        _ => return Err(SignError::BadSignature("not an ECDSA key")),
    };
    if let Some((r, s)) = der_scalars(value) {
        return if in_scalar_range(&r, order) && in_scalar_range(&s, order) {
            Ok(value.to_vec())
        } else {
            Err(SignError::BadSignature("an ECDSA value outside the group order"))
        };
    }
    if value.len() == 2 * scalar {
        let (r, s) = value.split_at(scalar);
        if in_scalar_range(r, order) && in_scalar_range(s, order) {
            return Ok(sequence([asn1::unsigned(r).as_slice(), asn1::unsigned(s).as_slice()]));
        }
        return Err(SignError::BadSignature("an ECDSA value outside the group order"));
    }
    Err(SignError::BadSignature(
        "neither a strict DER nor a raw r and s signature",
    ))
}

/// The CMS `ContentInfo` for a detached signature: the signer's signature value inside a
/// `SignerInfo` over the prepared `attributes`, with `certificates` (signer first).
///
/// # Errors
/// [`SignError::BadSignature`] for a value that doesn't fit the algorithm.
pub(crate) fn signed_data(
    attributes: &Attributes,
    leaf: &Leaf,
    certificates: &[Vec<u8>],
    digest: DigestAlgorithm,
    value: &[u8],
) -> Result<Vec<u8>> {
    let signature = match leaf.algorithm {
        // PKCS#1 v1.5 makes a value as long as the modulus, no more and no less.
        SignatureAlgorithm::RsaPkcs1v15 if value.len() == leaf.modulus_len => value.to_vec(),
        SignatureAlgorithm::RsaPkcs1v15 => {
            return Err(SignError::BadSignature("an RSA value as long as the key's modulus"));
        }
        algorithm => ecdsa_signature_to_der(algorithm, value)?,
    };
    // The attributes go in the SignerInfo under [0] IMPLICIT: the SET's tag replaced.
    let mut implicit = attributes.to_be_signed.clone();
    if let Some(tag) = implicit.first_mut() {
        *tag = 0xa0;
    }
    let sid = sequence([leaf.issuer.as_slice(), leaf.serial.as_slice()]);
    let signer_info = sequence([
        asn1::small(1).as_slice(),
        sid.as_slice(),
        digest_identifier(digest)?.as_slice(),
        implicit.as_slice(),
        signature_identifier(leaf.algorithm, digest)?.as_slice(),
        octets(&signature).as_slice(),
    ]);
    let certs = tlv(0xa0, &certificates.concat());
    let signed_data = sequence([
        asn1::small(1).as_slice(),
        set_of(vec![digest_identifier(digest)?]).as_slice(),
        sequence([oid(ID_DATA).as_slice()]).as_slice(),
        certs.as_slice(),
        set_of(vec![signer_info]).as_slice(),
    ]);
    Ok(sequence([
        oid(ID_SIGNED_DATA).as_slice(),
        tlv(0xa0, &signed_data).as_slice(),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_conversion_applies_the_offset_across_midnight_and_year() {
        let d: PdfDate = "D:20261231233000-02'00'".parse().unwrap();
        assert_eq!(to_utc(&d), (2027, 1, 1, 1, 30, 0));
        let d: PdfDate = "D:20240229000000+01'00'".parse().unwrap();
        assert_eq!(to_utc(&d), (2024, 2, 28, 23, 0, 0));
        let d: PdfDate = "D:20261130120000Z".parse().unwrap();
        assert_eq!(signing_time(&d), tlv(0x17, b"261130120000Z"));
    }

    /// RFC 5652 §11.3: a `UTCTime` from 1950 to 2049, a `GeneralizedTime` outside it.
    #[test]
    fn the_signing_time_changes_form_at_the_boundaries_of_utc_time() {
        let at = |s: &str| signing_time(&s.parse::<PdfDate>().unwrap());
        assert_eq!(at("D:19500101000000Z"), tlv(0x17, b"500101000000Z"));
        assert_eq!(at("D:20491231235959Z"), tlv(0x17, b"491231235959Z"));
        assert_eq!(at("D:20500101000000Z"), tlv(0x18, b"20500101000000Z"));
        assert_eq!(at("D:19491231235959Z"), tlv(0x18, b"19491231235959Z"));
        // An offset that carries the instant over the boundary moves the form with it.
        assert_eq!(at("D:20491231235959-01'00'"), tlv(0x18, b"20500101005959Z"));
    }

    fn raw(r: u8, s: u8) -> Vec<u8> {
        let mut v = vec![0u8; 64];
        v[31] = r;
        v[63] = s;
        v
    }

    #[test]
    fn a_raw_signature_is_wrapped_and_a_der_one_kept() {
        let p256 = SignatureAlgorithm::EcdsaP256;
        let der = ecdsa_signature_to_der(p256, &raw(7, 9)).unwrap();
        assert_eq!(der, [0x30, 6, 2, 1, 7, 2, 1, 9]);
        assert_eq!(ecdsa_signature_to_der(p256, &der).unwrap(), der);
        // A DER value as long as a raw one is read as DER.
        let mut long_r = vec![0x7f; 31];
        long_r.insert(0, 0x7f);
        let body = [asn1::unsigned(&long_r), asn1::unsigned(&[5])].concat();
        let longest = tlv(0x30, &body);
        assert_eq!(ecdsa_signature_to_der(p256, &longest).unwrap(), longest);
    }

    #[test]
    fn what_is_not_a_strict_signature_is_refused() {
        let p256 = SignatureAlgorithm::EcdsaP256;
        let bad: [&[u8]; 9] = [
            &[1, 2, 3],
            &[0x30, 6, 2, 1, 7, 2, 1, 9, 0],    // trailing byte
            &[0x30, 0x81, 6, 2, 1, 7, 2, 1, 9], // long-form length for a short one
            &[0x30, 7, 2, 2, 0, 7, 2, 1, 9],    // a padded INTEGER
            &[0x30, 6, 2, 1, 0x87, 2, 1, 9],    // negative
            &[0x30, 6, 2, 1, 0, 2, 1, 9],       // r is zero
            &[0x30, 8, 2, 1, 7, 2, 1, 9, 5, 0], // a third element
            &[0x30, 5, 2, 1, 7, 2, 0],          // an empty INTEGER
            &[0x31, 6, 2, 1, 7, 2, 1, 9],       // a SET
        ];
        for value in bad {
            assert!(ecdsa_signature_to_der(p256, value).is_err(), "{value:?}");
        }
        assert!(ecdsa_signature_to_der(p256, &raw(0, 9)).is_err(), "r is zero");
        assert!(
            ecdsa_signature_to_der(p256, &[0xff; 64]).is_err(),
            "r is above the order"
        );
        assert!(ecdsa_signature_to_der(SignatureAlgorithm::EcdsaP384, &[0xff; 96]).is_err());
        assert!(ecdsa_signature_to_der(SignatureAlgorithm::RsaPkcs1v15, &raw(7, 9)).is_err());
    }

    #[test]
    fn an_unknown_digest_is_an_error_not_sha_256() {
        assert_eq!(hash(DigestAlgorithm::Sha384, b"x").unwrap().len(), 48);
        assert_eq!(
            hash_parts(DigestAlgorithm::Sha256, &[b"a", b"b"]).unwrap(),
            hash(DigestAlgorithm::Sha256, b"ab").unwrap()
        );
    }
}
