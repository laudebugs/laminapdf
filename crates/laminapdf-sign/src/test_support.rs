//! Keys and certificates for tests, made in memory from the operating system's randomness: no
//! key material is written in source or on disk. A throwaway CA signs the end-entity certificate
//! the way the fixtures' scripts do (`fixtures/signed/make.py`).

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
        tlv(0x18, b"20200101000000Z").as_slice(),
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
    ($make:ident, $module:ident, $len:expr, $hash_oid:expr) => {
        /// A fresh end-entity key under a fresh throwaway CA, on this curve.
        #[must_use]
        pub fn $make() -> TestIdentity {
            use $module::ecdsa::{Signature, SigningKey};
            let random = || loop {
                let mut bytes = [0u8; $len];
                if getrandom::fill(&mut bytes).is_ok()
                    && let Ok(key) = SigningKey::from_slice(&bytes)
                {
                    return key;
                }
            };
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
                pkcs8: key
                    .to_pkcs8_der()
                    .map(|d| d.as_bytes().to_vec())
                    .unwrap_or_default(),
                certificates: vec![leaf, ca],
            }
        }
    };
}

curve!(
    p256_identity,
    p256,
    32,
    &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]
);
curve!(
    p384_identity,
    p384,
    48,
    &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03]
);
