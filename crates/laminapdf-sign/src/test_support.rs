//! Keys and certificates for tests, made in memory from the operating system's randomness: no
//! key material is written in source or on disk. A throwaway CA signs the end-entity certificate
//! the way the fixtures' scripts do (`fixtures/signed/make.py`).

use p256::elliptic_curve::Generate;
use p256::pkcs8::EncodePrivateKey;
use p256::pkcs8::EncodePublicKey;
use signature::Signer as _;

use crate::asn1::{octets, oid, sequence, set_of, small, tlv};

const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
const KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x0f];
const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];

/// A key and the certificate chain for it: end entity first, then the CA.
#[derive(Debug, Clone)]
pub struct TestIdentity {
    /// The end entity's PKCS#8 key, DER.
    pub pkcs8: Vec<u8>,
    /// The CA's PKCS#8 key, DER: for tests that make revocation data the CA signs.
    pub ca_pkcs8: Vec<u8>,
    /// The certificates, DER: the end entity's, then the CA's.
    pub certificates: Vec<Vec<u8>>,
}

fn name(common_name: &str) -> Vec<u8> {
    let attribute = sequence([
        oid(COMMON_NAME).as_slice(),
        tlv(0x0c, common_name.as_bytes()).as_slice(),
    ]);
    sequence([set_of(vec![attribute]).as_slice()])
}

/// The to-be-signed part of a certificate; `algorithm` is the issuer's signature algorithm.
fn tbs(subject: &str, spki: &[u8], issuer: &str, algorithm: &[u8], serial: u8, ca: bool) -> Vec<u8> {
    let validity = sequence([
        tlv(0x17, b"200101000000Z").as_slice(),
        tlv(0x18, b"20500101000000Z").as_slice(),
    ]);
    // digitalSignature (and keyCertSign for a CA), critical.
    let usage = if ca { [0x01, 0x06] } else { [0x07, 0x80] };
    let key_usage = sequence([
        oid(KEY_USAGE).as_slice(),
        tlv(0x01, &[0xff]).as_slice(),
        octets(&tlv(0x03, &usage)).as_slice(),
    ]);
    let constraints = sequence([
        oid(BASIC_CONSTRAINTS).as_slice(),
        tlv(0x01, &[0xff]).as_slice(),
        octets(&sequence([tlv(0x01, &[if ca { 0xff } else { 0x00 }]).as_slice()])).as_slice(),
    ]);
    let extensions = tlv(0xa3, &sequence([key_usage.as_slice(), constraints.as_slice()]));
    sequence([
        tlv(0xa0, &small(2)).as_slice(),
        small(serial).as_slice(),
        algorithm,
        name(issuer).as_slice(),
        validity.as_slice(),
        name(subject).as_slice(),
        spki,
        extensions.as_slice(),
    ])
}

macro_rules! curve {
    ($make:ident, $module:ident, $hash_oid:expr) => {
        /// A fresh end-entity key under a fresh throwaway CA, on this curve.
        #[must_use]
        pub fn $make() -> TestIdentity {
            use $module::ecdsa::{Signature, SigningKey};
            // The curve crate's own generator, from the operating system's randomness.
            let random = SigningKey::generate;
            let ca_key = random();
            let key = random();
            let algorithm = sequence([oid($hash_oid).as_slice()]);
            let cert = |subject: &str, subject_key: &SigningKey, issuer: &str, serial: u8, ca: bool| {
                let spki = subject_key
                    .verifying_key()
                    .to_public_key_der()
                    .map(|d| d.as_bytes().to_vec())
                    .unwrap_or_default();
                let body = tbs(subject, &spki, issuer, &algorithm, serial, ca);
                let signature: Signature = ca_key.sign(&body);
                let value = tlv(0x03, &[&[0u8][..], signature.to_der().as_bytes()].concat());
                sequence([body.as_slice(), algorithm.as_slice(), value.as_slice()])
            };
            let ca = cert("Lamina test CA", &ca_key, "Lamina test CA", 1, true);
            let leaf = cert("Lamina test signer", &key, "Lamina test CA", 2, false);
            TestIdentity {
                ca_pkcs8: ca_key
                    .to_pkcs8_der()
                    .map(|d| d.as_bytes().to_vec())
                    .unwrap_or_default(),
                pkcs8: key
                    .to_pkcs8_der()
                    .map(|d| d.as_bytes().to_vec())
                    .unwrap_or_default(),
                certificates: vec![leaf, ca],
            }
        }
    };
}

curve!(p256_identity, p256, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]);
curve!(p384_identity, p384, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03]);

/// What an OCSP response says of the end entity.
#[derive(Debug, Clone, Copy)]
pub enum OcspAnswer {
    /// Not revoked.
    Good,
    /// Revoked at this time, `YYMMDDHHMMSSZ`.
    Revoked(&'static str),
    /// The responder does not know the certificate.
    Unknown,
}

/// The end entity's serial number, which the CA's CRLs and OCSP responses name.
pub const LEAF_SERIAL: u8 = 2;

fn ca_sign(id: &TestIdentity, body: &[u8]) -> Vec<u8> {
    use p256::pkcs8::DecodePrivateKey as _;
    p256::ecdsa::SigningKey::from_pkcs8_der(&id.ca_pkcs8)
        .map(|key| {
            let signature: p256::ecdsa::Signature = key.sign(body);
            signature.to_der().as_bytes().to_vec()
        })
        .unwrap_or_default()
}

const ECDSA_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];

/// A CRL the CA signed, listing `revoked_serials` as revoked at `revoked_at` (`YYMMDDHHMMSSZ`).
#[must_use]
pub fn crl(
    id: &TestIdentity,
    revoked_serials: &[u8],
    revoked_at: &str,
    this_update: &str,
    next_update: &str,
) -> Vec<u8> {
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    let revoked: Vec<Vec<u8>> = revoked_serials
        .iter()
        .map(|serial| sequence([small(*serial).as_slice(), tlv(0x17, revoked_at.as_bytes()).as_slice()]))
        .collect();
    let mut fields = vec![
        small(1),
        algorithm.clone(),
        name("Lamina test CA"),
        tlv(0x17, this_update.as_bytes()),
        tlv(0x17, next_update.as_bytes()),
    ];
    if !revoked.is_empty() {
        fields.push(sequence(revoked.iter().map(Vec::as_slice)));
    }
    let tbs = sequence(fields.iter().map(Vec::as_slice));
    let value = tlv(0x03, &[&[0u8][..], ca_sign(id, &tbs).as_slice()].concat());
    sequence([tbs.as_slice(), algorithm.as_slice(), value.as_slice()])
}

/// An OCSP response the CA signed about the end entity.
#[must_use]
pub fn ocsp_response(id: &TestIdentity, answer: OcspAnswer, this_update: &str, next_update: &str) -> Vec<u8> {
    use sha2::{Digest as _, Sha256};
    let sha256 = sequence([oid(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]).as_slice()]);
    let ca_name = name("Lamina test CA");
    let ca_spki_bits = key_bits(id.certificates.get(1).map_or(&[][..], Vec::as_slice));
    let cert_id = sequence([
        sha256.as_slice(),
        octets(&Sha256::digest(&ca_name)).as_slice(),
        octets(&Sha256::digest(&ca_spki_bits)).as_slice(),
        small(LEAF_SERIAL).as_slice(),
    ]);
    let status = match answer {
        OcspAnswer::Good => vec![0x80, 0x00],
        OcspAnswer::Revoked(at) => tlv(0xa1, &tlv(0x18, format!("20{at}").as_bytes())),
        OcspAnswer::Unknown => vec![0x82, 0x00],
    };
    let single = sequence([
        cert_id.as_slice(),
        status.as_slice(),
        tlv(0x18, format!("20{this_update}").as_bytes()).as_slice(),
        tlv(0xa0, &tlv(0x18, format!("20{next_update}").as_bytes())).as_slice(),
    ]);
    let data = sequence([
        tlv(0xa1, &ca_name).as_slice(),
        tlv(0x18, format!("20{this_update}").as_bytes()).as_slice(),
        sequence([single.as_slice()]).as_slice(),
    ]);
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    let value = tlv(0x03, &[&[0u8][..], ca_sign(id, &data).as_slice()].concat());
    let basic = sequence([data.as_slice(), algorithm.as_slice(), value.as_slice()]);
    let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
    let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
    sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()])
}

/// The contents of the public key BIT STRING of the certificate `der`.
fn key_bits(der: &[u8]) -> Vec<u8> {
    crate::x509::Certificate::parse(der)
        .and_then(|c| {
            let spki = crate::asn1::whole(c.spki, false)?;
            let items = crate::asn1::parts(&spki, 0x30)?;
            crate::asn1::bit_string(items.get(1)?).map(|(bytes, _)| bytes.to_vec())
        })
        .unwrap_or_default()
}
