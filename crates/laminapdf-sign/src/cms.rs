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

/// The digest's `AlgorithmIdentifier` content: OID only, no parameters (RFC 5754 §2).
fn digest_oid(digest: DigestAlgorithm) -> &'static [u8] {
    match digest {
        DigestAlgorithm::Sha384 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02],
        DigestAlgorithm::Sha512 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03],
        _ => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01],
    }
}

fn digest_identifier(digest: DigestAlgorithm) -> Vec<u8> {
    sequence([oid(digest_oid(digest)).as_slice()])
}

/// The signature `AlgorithmIdentifier`: ecdsa-with-SHA2 (no parameters) or sha2WithRSAEncryption
/// (NULL parameters).
fn signature_identifier(algorithm: SignatureAlgorithm, digest: DigestAlgorithm) -> Vec<u8> {
    let (ecdsa, rsa): (u8, u8) = match digest {
        DigestAlgorithm::Sha384 => (0x03, 0x0c),
        DigestAlgorithm::Sha512 => (0x04, 0x0d),
        _ => (0x02, 0x0b),
    };
    match algorithm {
        SignatureAlgorithm::RsaPkcs1v15 => sequence([
            oid(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, rsa]).as_slice(),
            null().as_slice(),
        ]),
        _ => sequence([oid(&[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, ecdsa]).as_slice()]),
    }
}

/// `data` hashed with `digest`.
pub(crate) fn hash(digest: DigestAlgorithm, data: &[u8]) -> Vec<u8> {
    match digest {
        DigestAlgorithm::Sha384 => Sha384::digest(data).to_vec(),
        DigestAlgorithm::Sha512 => Sha512::digest(data).to_vec(),
        _ => Sha256::digest(data).to_vec(),
    }
}

fn attribute(kind: &[u8], value: &[u8]) -> Vec<u8> {
    sequence([oid(kind).as_slice(), tlv(0x31, value).as_slice()])
}

/// The signing-certificate-v2 attribute value (RFC 5035): one `ESSCertIDv2` with the hash of the
/// certificate and its issuer and serial number. The hash algorithm is left out for SHA-256, its
/// DER default.
fn signing_certificate_v2(certificate: &[u8], leaf: &Leaf, digest: DigestAlgorithm) -> Vec<u8> {
    // GeneralNames holding one directoryName: [4] EXPLICIT Name.
    let issuer = tlv(0x30, &tlv(0xa4, &leaf.issuer));
    let issuer_serial = sequence([issuer.as_slice(), leaf.serial.as_slice()]);
    let cert_hash = octets(&hash(digest, certificate));
    let id = if digest == DigestAlgorithm::Sha256 {
        sequence([cert_hash.as_slice(), issuer_serial.as_slice()])
    } else {
        sequence([
            digest_identifier(digest).as_slice(),
            cert_hash.as_slice(),
            issuer_serial.as_slice(),
        ])
    };
    // SigningCertificateV2 ::= SEQUENCE { certs SEQUENCE OF ESSCertIDv2 }.
    sequence([sequence([id.as_slice()]).as_slice()])
}

/// `date` as a `UTCTime` in UTC.
fn utc_time(date: &PdfDate) -> Vec<u8> {
    let (y, mo, d, h, mi, s) = to_utc(date);
    let text = format!("{:02}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z", y % 100);
    tlv(0x17, text.as_bytes())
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
) -> Attributes {
    let mut attributes = vec![
        attribute(CONTENT_TYPE, &oid(ID_DATA)),
        attribute(MESSAGE_DIGEST, &octets(message_digest)),
    ];
    match subfilter {
        // PAdES carries the claimed time in `/M`, and no signing-time attribute.
        SubFilter::CadesDetached => attributes.push(attribute(
            SIGNING_CERTIFICATE_V2,
            &signing_certificate_v2(certificate, leaf, digest),
        )),
        _ => attributes.push(attribute(SIGNING_TIME, &utc_time(claimed_time))),
    }
    Attributes {
        to_be_signed: set_of(attributes),
    }
}

/// Converts an ECDSA signature value to DER `Ecdsa-Sig-Value`: a raw `r ‖ s` (WebCrypto's IEEE
/// P1363 form) is wrapped, a DER one is checked and kept. `finish_signature` does this itself;
/// it is public for a signer that wants the DER of its own answer.
///
/// # Errors
/// [`SignError::BadSignature`] for a value of neither form, and for an RSA `algorithm`.
///
/// Added in 0.7.0.
pub fn ecdsa_signature_to_der(algorithm: SignatureAlgorithm, value: &[u8]) -> Result<Vec<u8>> {
    let Some(scalar) = algorithm.scalar_len() else {
        return Err(SignError::BadSignature("not an ECDSA key"));
    };
    if value.len() == 2 * scalar {
        let (r, s) = value.split_at(scalar);
        return Ok(sequence([asn1::unsigned(r).as_slice(), asn1::unsigned(s).as_slice()]));
    }
    let der = asn1::read(value)
        .filter(|(e, rest)| e.tag == 0x30 && rest.is_empty())
        .and_then(|(e, _)| asn1::children(e.content))
        .filter(|parts| {
            parts.len() == 2
                && parts
                    .iter()
                    .all(|p| p.tag == 0x02 && p.content.first().is_some_and(|b| b & 0x80 == 0))
        });
    if der.is_none() {
        return Err(SignError::BadSignature("neither a DER nor a raw r and s signature"));
    }
    Ok(value.to_vec())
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
        SignatureAlgorithm::RsaPkcs1v15 => value.to_vec(),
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
        digest_identifier(digest).as_slice(),
        implicit.as_slice(),
        signature_identifier(leaf.algorithm, digest).as_slice(),
        octets(&signature).as_slice(),
    ]);
    let certs = tlv(0xa0, &certificates.concat());
    let signed_data = sequence([
        asn1::small(1).as_slice(),
        set_of(vec![digest_identifier(digest)]).as_slice(),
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
        let d: PdfDate = "D:20261231233000-0200".parse().unwrap();
        assert_eq!(to_utc(&d), (2027, 1, 1, 1, 30, 0));
        let d: PdfDate = "D:20240229000000+0100".parse().unwrap();
        assert_eq!(to_utc(&d), (2024, 2, 28, 23, 0, 0));
        let d: PdfDate = "D:20261130120000Z".parse().unwrap();
        assert_eq!(utc_time(&d), tlv(0x17, b"261130120000Z"));
    }

    #[test]
    fn a_raw_signature_is_wrapped_and_a_bad_one_refused() {
        let raw = [0x80u8; 64];
        let der = ecdsa_signature_to_der(SignatureAlgorithm::EcdsaP256, &raw).unwrap();
        assert_eq!(der.get(..2), Some(&[0x30, 0x46][..]));
        assert_eq!(
            ecdsa_signature_to_der(SignatureAlgorithm::EcdsaP256, &der).unwrap(),
            der
        );
        assert!(ecdsa_signature_to_der(SignatureAlgorithm::EcdsaP256, &[1, 2, 3]).is_err());
        assert!(ecdsa_signature_to_der(SignatureAlgorithm::RsaPkcs1v15, &raw).is_err());
    }
}
