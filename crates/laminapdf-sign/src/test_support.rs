//! Keys and certificates for tests, made in memory from the operating system's randomness: no
//! key material is written in source or on disk. A throwaway CA signs the end-entity certificate
//! the way the fixtures' scripts do (`fixtures/signed/make.py`).

use p256::elliptic_curve::Generate;
use p256::pkcs8::EncodePrivateKey;
use p256::pkcs8::EncodePublicKey;
use signature::Signer as _;

use crate::asn1::{octets, oid, sequence, set_of, small, tlv, unsigned};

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
fn tbs(subject: &str, spki: &[u8], issuer: &str, algorithm: &[u8], serial: u8, ca: bool, extra: &[Vec<u8>]) -> Vec<u8> {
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
    let mut all = vec![key_usage, constraints];
    all.extend(extra.iter().cloned());
    let extensions = tlv(0xa3, &sequence(all.iter().map(Vec::as_slice)));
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
                let body = tbs(subject, &spki, issuer, &algorithm, serial, ca, &[]);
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

/// An extension: its OID content octets, whether it is critical, and its DER value.
fn extension(id: &[u8], critical: bool, value: &[u8]) -> Vec<u8> {
    let mut parts = vec![oid(id)];
    if critical {
        parts.push(tlv(0x01, &[0xff]));
    }
    parts.push(octets(value));
    sequence(parts.iter().map(Vec::as_slice))
}

/// `id-kp-OCSPSigning` and `id-kp-timeStamping`, for `extKeyUsage`.
const KP_OCSP_SIGNING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x09];
const KP_TIME_STAMPING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08];
const EXT_KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x25];
/// `nameConstraints`.
pub const NAME_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x1e];

/// A P-256 certificate for `subject_key`, signed by `issuer_key` (named `issuer`), with the
/// `extra` extensions beside key usage and basic constraints.
fn p256_cert(
    subject: &str,
    subject_key: &p256::ecdsa::SigningKey,
    issuer: &str,
    issuer_key: &p256::ecdsa::SigningKey,
    serial: u8,
    ca: bool,
    extra: &[Vec<u8>],
) -> Vec<u8> {
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    let spki = subject_key
        .verifying_key()
        .to_public_key_der()
        .map(|d| d.as_bytes().to_vec())
        .unwrap_or_default();
    let body = tbs(subject, &spki, issuer, &algorithm, serial, ca, extra);
    let signature: p256::ecdsa::Signature = issuer_key.sign(&body);
    let value = tlv(0x03, &[&[0u8][..], signature.to_der().as_bytes()].concat());
    sequence([body.as_slice(), algorithm.as_slice(), value.as_slice()])
}

/// A certificate chain of three: an end entity under a sub-CA under a root. `sub_ca_extension`, when given, is added to the
/// sub-CA's certificate as `(OID, critical, value)`. The identity's certificates are the end
/// entity's, the sub-CA's and the root's.
#[must_use]
pub fn p256_sub_ca_identity(sub_ca_extension: Option<(&[u8], bool, &[u8])>) -> TestIdentity {
    use p256::ecdsa::SigningKey;
    let (root, sub, leaf) = (SigningKey::generate(), SigningKey::generate(), SigningKey::generate());
    let extra: Vec<Vec<u8>> = sub_ca_extension
        .iter()
        .map(|(id, critical, value)| extension(id, *critical, value))
        .collect();
    let certificates = vec![
        p256_cert("Lamina test leaf", &leaf, "Lamina test sub CA", &sub, 3, false, &[]),
        p256_cert("Lamina test sub CA", &sub, "Lamina test root", &root, 2, true, &extra),
        p256_cert("Lamina test root", &root, "Lamina test root", &root, 1, true, &[]),
    ];
    TestIdentity {
        pkcs8: leaf.to_pkcs8_der().map(|d| d.as_bytes().to_vec()).unwrap_or_default(),
        ca_pkcs8: sub.to_pkcs8_der().map(|d| d.as_bytes().to_vec()).unwrap_or_default(),
        certificates,
    }
}

/// The value of a critical `nameConstraints` that permits only names under `CN=Elsewhere`.
#[must_use]
pub fn elsewhere_only_constraint() -> Vec<u8> {
    let permitted = tlv(
        0xa0,
        &sequence([sequence([tlv(0xa4, &name("Elsewhere")).as_slice()]).as_slice()]),
    );
    sequence([permitted.as_slice()])
}

/// An OCSP response about the end entity that a delegated responder signed (a key and a
/// certificate the CA issued, with `id-kp-OCSPSigning`), carrying the responder's certificate.
#[must_use]
pub fn delegated_ocsp_response(id: &TestIdentity, answer: OcspAnswer, this_update: &str, next_update: &str) -> Vec<u8> {
    use p256::ecdsa::SigningKey;
    use p256::pkcs8::DecodePrivateKey as _;
    use sha2::{Digest as _, Sha256};
    let Ok(ca_key) = SigningKey::from_pkcs8_der(&id.ca_pkcs8) else {
        return Vec::new();
    };
    let responder = SigningKey::generate();
    let eku = extension(EXT_KEY_USAGE, false, &sequence([oid(KP_OCSP_SIGNING).as_slice()]));
    let cert = p256_cert(
        "Lamina test responder",
        &responder,
        "Lamina test CA",
        &ca_key,
        9,
        false,
        &[eku],
    );
    let sha256 = sequence([oid(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]).as_slice()]);
    let ca_name = name("Lamina test CA");
    let cert_id = sequence([
        sha256.as_slice(),
        octets(&Sha256::digest(&ca_name)).as_slice(),
        octets(&Sha256::digest(key_bits(
            id.certificates.get(1).map_or(&[][..], Vec::as_slice),
        )))
        .as_slice(),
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
        tlv(0xa1, &name("Lamina test responder")).as_slice(),
        tlv(0x18, format!("20{this_update}").as_bytes()).as_slice(),
        sequence([single.as_slice()]).as_slice(),
    ]);
    let signature: p256::ecdsa::Signature = responder.sign(&data);
    let value = tlv(0x03, &[&[0u8][..], signature.to_der().as_bytes()].concat());
    let certs = tlv(0xa0, &sequence([cert.as_slice()]));
    let basic = sequence([
        data.as_slice(),
        sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
        value.as_slice(),
        certs.as_slice(),
    ]);
    let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
    let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
    sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()])
}

/// `id-kp-timeStamping` as a critical `extKeyUsage` value, for a timestamp authority's
/// certificate.
#[must_use]
pub fn time_stamping_usage() -> Vec<u8> {
    sequence([oid(KP_TIME_STAMPING).as_slice()])
}

/// A P-256 certificate for `key` the CA of `id` issued, with `extKeyUsage` `usage` (critical),
/// named `subject`: a timestamp authority's, for tests.
#[must_use]
pub fn ca_issued_certificate(
    id: &TestIdentity,
    key: &p256::ecdsa::SigningKey,
    subject: &str,
    usage: Option<(&[u8], bool)>,
) -> Vec<u8> {
    use p256::pkcs8::DecodePrivateKey as _;
    let Ok(ca_key) = p256::ecdsa::SigningKey::from_pkcs8_der(&id.ca_pkcs8) else {
        return Vec::new();
    };
    let extra: Vec<Vec<u8>> = usage
        .iter()
        .map(|(u, critical)| extension(EXT_KEY_USAGE, *critical, u))
        .collect();
    p256_cert(subject, key, "Lamina test CA", &ca_key, 20, false, &extra)
}

/// A certificate that states `basicConstraints` twice, which RFC 5280 §4.2 forbids.
#[must_use]
pub fn certificate_with_a_repeated_extension() -> Vec<u8> {
    let key = p256::ecdsa::SigningKey::generate();
    let again = extension(BASIC_CONSTRAINTS, true, &sequence([tlv(0x01, &[0xff]).as_slice()]));
    p256_cert(
        "Lamina test repeat",
        &key,
        "Lamina test repeat",
        &key,
        1,
        true,
        &[again],
    )
}

/// `id-kp-timeStamping`, `id-kp-OCSPSigning`, `id-kp-emailProtection`, `anyExtendedKeyUsage` and
/// Adobe's document signing, as `extKeyUsage` purposes.
pub const PURPOSE_TIME_STAMPING: &[u8] = KP_TIME_STAMPING;
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_OCSP_SIGNING: &[u8] = KP_OCSP_SIGNING;
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_EMAIL_PROTECTION: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x04];
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_CLIENT_AUTH: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x02];
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_DOCUMENT_SIGNING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x24];
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_ADOBE_DOCUMENT_SIGNING: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf6, 0x2f, 0x01, 0x01, 0x05];

/// An end entity under a CA like [`p256_identity`], whose certificate states `purposes` as an
/// `extKeyUsage`, critical or not.
#[must_use]
pub fn p256_identity_with_purposes(purposes: &[&[u8]], critical: bool) -> TestIdentity {
    use p256::ecdsa::SigningKey;
    let (ca, leaf) = (SigningKey::generate(), SigningKey::generate());
    let list = sequence(
        purposes
            .iter()
            .map(|p| oid(p))
            .collect::<Vec<_>>()
            .iter()
            .map(Vec::as_slice),
    );
    let usage = extension(EXT_KEY_USAGE, critical, &list);
    TestIdentity {
        pkcs8: leaf.to_pkcs8_der().map(|d| d.as_bytes().to_vec()).unwrap_or_default(),
        ca_pkcs8: ca.to_pkcs8_der().map(|d| d.as_bytes().to_vec()).unwrap_or_default(),
        certificates: vec![
            p256_cert("Lamina test signer", &leaf, "Lamina test CA", &ca, 2, false, &[usage]),
            p256_cert("Lamina test CA", &ca, "Lamina test CA", &ca, 1, true, &[]),
        ],
    }
}

/// What a hostile file can hand a validator: 64 certificates of one key, each named `Lamina flood`
/// as subject and issuer with serials 1 to 64 (none has a valid issuer's signature to offer), and
/// one OCSP response from that name with an answer for each serial. Given to validation many
/// times over, the checks it makes must not multiply.
#[must_use]
pub fn fan_out_flood() -> (Vec<Vec<u8>>, Vec<u8>) {
    use p256::ecdsa::SigningKey;
    use sha2::{Digest as _, Sha256};
    let key = SigningKey::generate();
    let certs: Vec<Vec<u8>> = (1..=64u8)
        .map(|n| p256_cert("Lamina flood", &key, "Lamina flood", &key, n, true, &[]))
        .collect();
    let sha256 = sequence([oid(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]).as_slice()]);
    let who = name("Lamina flood");
    let key_hash = Sha256::digest(key_bits(certs.first().map_or(&[][..], Vec::as_slice)));
    let singles: Vec<Vec<u8>> = (1..=64u8)
        .map(|n| {
            let id = sequence([
                sha256.as_slice(),
                octets(&Sha256::digest(&who)).as_slice(),
                octets(&key_hash).as_slice(),
                small(n).as_slice(),
            ]);
            sequence([
                id.as_slice(),
                [0x80, 0x00].as_slice(),
                tlv(0x18, b"20261120000000Z").as_slice(),
                tlv(0xa0, &tlv(0x18, b"20270101000000Z")).as_slice(),
            ])
        })
        .collect();
    let data = sequence([
        tlv(0xa1, &who).as_slice(),
        tlv(0x18, b"20261120000000Z").as_slice(),
        sequence(singles.iter().map(Vec::as_slice)).as_slice(),
    ]);
    let signature: p256::ecdsa::Signature = key.sign(&data);
    let value = tlv(0x03, &[&[0u8][..], signature.to_der().as_bytes()].concat());
    let basic = sequence([
        data.as_slice(),
        sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
        value.as_slice(),
    ]);
    let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
    let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
    (certs, sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()]))
}

/// What a file alone can hand a validator to make it hash: 64 certificates named `F` (different
/// keys, serial 1, issued by one key) and `count` distinct OCSP responses with 1,024 SHA-512
/// answers each, all for serial 1 with the right name hash and a wrong key hash, so no
/// signature is ever checked.
#[must_use]
pub fn hash_flood(count: usize) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    use p256::ecdsa::SigningKey;
    use sha2::{Digest as _, Sha512};
    let issuer = SigningKey::generate();
    let certs: Vec<Vec<u8>> = (0..64)
        .map(|_| p256_cert("F", &SigningKey::generate(), "F", &issuer, 1, true, &[]))
        .collect();
    let sha512 = sequence([oid(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03]).as_slice()]);
    let who = name("F");
    let id = sequence([
        sha512.as_slice(),
        octets(&Sha512::digest(&who)).as_slice(),
        octets(&Sha512::digest(b"not the issuer's key")).as_slice(),
        small(1).as_slice(),
    ]);
    let single = sequence([
        id.as_slice(),
        [0x80, 0x00].as_slice(),
        tlv(0x18, b"20261120000000Z").as_slice(),
    ]);
    let responses = (0..count)
        .map(|i| {
            let produced = format!("2026112000{:02}{:02}Z", i / 60, i % 60);
            let data = sequence([
                tlv(0xa1, &who).as_slice(),
                tlv(0x18, produced.as_bytes()).as_slice(),
                sequence(std::iter::repeat_n(single.as_slice(), 1024)).as_slice(),
            ]);
            let value = tlv(0x03, &[&[0u8][..], Sha512::digest(&data).as_slice()].concat());
            let basic = sequence([
                data.as_slice(),
                sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
                value.as_slice(),
            ]);
            let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
            let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
            sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()])
        })
        .collect();
    (certs, responses)
}

/// A CRL the CA signed that lists `filler` serial numbers other than the end entity's and then the
/// end entity's, revoked at 2026-11-25: a CA's list can hold many thousands.
#[must_use]
pub fn large_crl(id: &TestIdentity, filler: u32) -> Vec<u8> {
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    let entry = |serial: &[u8]| sequence([unsigned(serial).as_slice(), tlv(0x17, b"261125000000Z").as_slice()]);
    let mut revoked: Vec<Vec<u8>> = (0..filler).map(|n| entry(&(1000 + n).to_be_bytes())).collect();
    revoked.push(entry(&[LEAF_SERIAL]));
    let tbs = sequence([
        small(1).as_slice(),
        algorithm.as_slice(),
        name("Lamina test CA").as_slice(),
        tlv(0x17, b"261120000000Z").as_slice(),
        tlv(0x17, b"270101000000Z").as_slice(),
        sequence(revoked.iter().map(Vec::as_slice)).as_slice(),
    ]);
    let value = tlv(0x03, &[&[0u8][..], ca_sign(id, &tbs).as_slice()].concat());
    sequence([tbs.as_slice(), algorithm.as_slice(), value.as_slice()])
}

/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_ANY: &[u8] = &[0x55, 0x1d, 0x25, 0x00];
/// See [`PURPOSE_TIME_STAMPING`].
pub const PURPOSE_MICROSOFT_DOCUMENT_SIGNING: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x03, 0x0c];

/// A certificate named `F`, serial 1, issued by itself, with a public key of an algorithm nobody
/// accepts and `key_len` bytes of key: a hostile file's way to make a validator hash.
fn big_key_certificate(index: u64, key_len: usize) -> (Vec<u8>, Vec<u8>) {
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    // The BIT STRING's unused-bits byte, the index (so no two keys are alike), then filler.
    let body: Vec<u8> = index
        .to_be_bytes()
        .into_iter()
        .chain(core::iter::repeat_n(0x5a, key_len.saturating_sub(8)))
        .collect();
    let key: Vec<u8> = core::iter::once(0).chain(body.iter().copied()).collect();
    let spki = sequence([
        sequence([oid(&[0x2a, 0x03, 0x04]).as_slice()]).as_slice(),
        tlv(0x03, &key).as_slice(),
    ]);
    let body = tbs("F", &spki, "F", &algorithm, 1, true, &[]);
    let value = tlv(0x03, &[&[0u8][..], &[0x5a; 8][..]].concat());
    let cert = sequence([body.as_slice(), algorithm.as_slice(), value.as_slice()]);
    (cert, body)
}

/// A file's way to spend a validator's work before the caller's data is read: `count` distinct
/// OCSP responses of 1,024 answers (one per hash algorithm with a wrong key hash, one that names
/// the real key, filler), and `big` certificates named `F` with `key_len` bytes of key beside the
/// real one (self-issued, the key signing the responses).
#[must_use]
pub fn work_flood(count: usize, big: usize, key_len: usize) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    use p256::ecdsa::SigningKey;
    use sha2::{Digest as _, Sha256};
    let key = SigningKey::generate();
    let real = p256_cert("F", &key, "F", &key, 1, true, &[]);
    let mut certs = vec![real.clone()];
    certs.extend((0..big as u64).map(|n| big_key_certificate(n, key_len).0));
    let who = name("F");
    let hashes: [&[u8]; 4] = [
        &[0x2b, 0x0e, 0x03, 0x02, 0x1a],
        &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01],
        &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02],
        &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03],
    ];
    let single = |h: &[u8], name_hash: &[u8], key_hash: &[u8], serial: u8| {
        let id = sequence([
            sequence([oid(h).as_slice()]).as_slice(),
            octets(name_hash).as_slice(),
            octets(key_hash).as_slice(),
            small(serial).as_slice(),
        ]);
        sequence([
            id.as_slice(),
            [0x80, 0x00].as_slice(),
            tlv(0x18, b"20261120000000Z").as_slice(),
            tlv(0xa0, &tlv(0x18, b"20270101000000Z")).as_slice(),
        ])
    };
    let mut singles: Vec<Vec<u8>> = hashes.iter().map(|h| single(h, &[1u8; 20], &[2u8; 20], 1)).collect();
    singles.push(single(
        hashes[1],
        &Sha256::digest(&who),
        &Sha256::digest(key_bits(&real)),
        1,
    ));
    while singles.len() < 1024 {
        singles.push(single(hashes[1], &[3u8; 32], &[4u8; 32], 99));
    }
    let responses = (0..count)
        .map(|i| {
            let produced = format!("2026112000{:02}{:02}Z", i / 60, i % 60);
            let data = sequence([
                tlv(0xa1, &who).as_slice(),
                tlv(0x18, produced.as_bytes()).as_slice(),
                sequence(singles.iter().map(Vec::as_slice)).as_slice(),
            ]);
            let signature: p256::ecdsa::Signature = key.sign(&data);
            let value = tlv(0x03, &[&[0u8][..], signature.to_der().as_bytes()].concat());
            let basic = sequence([
                data.as_slice(),
                sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
                value.as_slice(),
            ]);
            let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
            let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
            sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()])
        })
        .collect();
    (certs, responses)
}

/// A file's way to make a validator hash every key of the pool again and again: `n` certificates
/// named `F` with `key_len` bytes of key, and `count` responses that name their responder by key
/// hash and answer for the first 16 keys, so each of those is "found" as an issuer.
#[must_use]
pub fn responder_flood(count: usize, n: usize, key_len: usize) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    use sha2::{Digest as _, Sha256};
    let (certs, keys): (Vec<_>, Vec<_>) = (0..n as u64).map(|i| big_key_certificate(i, key_len)).unzip();
    let who = name("F");
    let sha256 = sequence([oid(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]).as_slice()]);
    let singles: Vec<Vec<u8>> = keys
        .iter()
        .take(16)
        .map(|k| {
            let id = sequence([
                sha256.as_slice(),
                octets(&Sha256::digest(&who)).as_slice(),
                octets(&Sha256::digest(k)).as_slice(),
                small(1).as_slice(),
            ]);
            sequence([
                id.as_slice(),
                [0x80, 0x00].as_slice(),
                tlv(0x18, b"20261120000000Z").as_slice(),
            ])
        })
        .collect();
    let responses = (0..count)
        .map(|i| {
            let produced = format!("2026112000{:02}{:02}Z", i / 60, i % 60);
            let data = sequence([
                tlv(0xa2, &octets(&[7u8; 20])).as_slice(),
                tlv(0x18, produced.as_bytes()).as_slice(),
                sequence(singles.iter().map(Vec::as_slice)).as_slice(),
            ]);
            let basic = sequence([
                data.as_slice(),
                sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
                tlv(0x03, &[&[0u8][..], &[0x5a; 8][..]].concat()).as_slice(),
            ]);
            let kind = oid(&[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01]);
            let bytes = tlv(0xa0, &sequence([kind.as_slice(), octets(&basic).as_slice()]));
            sequence([tlv(0x0a, &[0]).as_slice(), bytes.as_slice()])
        })
        .collect();
    (certs, responses)
}

/// Where the end entity sits in a [`big_crl`]'s list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafAt {
    /// Not listed.
    Nowhere,
    /// The first entry.
    First,
    /// The last entry, after every other.
    Last,
}

/// What a CRL's `issuingDistributionPoint` says.
#[derive(Debug, Clone, Copy, Default)]
pub struct DistributionPoint {
    /// `onlyContainsUserCerts`.
    pub only_user: bool,
    /// `onlyContainsCACerts`.
    pub only_ca: bool,
    /// Write TRUE as BER may, `01`, instead of DER's `ff`.
    pub ber_true: bool,
}

/// A CRL for the CA of `id` with `others` entries (serials from 1000 up) and the end entity placed
/// at `leaf`; its signature is the CA's when `signed` and otherwise made of the list's own digest,
/// which no key made. `scope`, when given, adds a critical `issuingDistributionPoint`.
#[must_use]
pub fn big_crl(
    id: &TestIdentity,
    others: u32,
    leaf: LeafAt,
    signed: bool,
    scope: Option<DistributionPoint>,
) -> Vec<u8> {
    use sha2::{Digest as _, Sha256};
    let algorithm = sequence([oid(ECDSA_SHA256).as_slice()]);
    let entry = |serial: &[u8]| sequence([unsigned(serial).as_slice(), tlv(0x17, b"261125000000Z").as_slice()]);
    let mut revoked: Vec<Vec<u8>> = Vec::new();
    if leaf == LeafAt::First {
        revoked.push(entry(&[LEAF_SERIAL]));
    }
    revoked.extend((0..others).map(|n| entry(&(1000 + n).to_be_bytes())));
    if leaf == LeafAt::Last {
        revoked.push(entry(&[LEAF_SERIAL]));
    }
    let mut fields = vec![
        small(1),
        algorithm.clone(),
        name("Lamina test CA"),
        tlv(0x17, b"261120000000Z"),
        tlv(0x17, b"270101000000Z"),
    ];
    if !revoked.is_empty() {
        fields.push(sequence(revoked.iter().map(Vec::as_slice)));
    }
    if let Some(point) = scope {
        let mut parts = Vec::new();
        if point.only_user {
            parts.push(vec![0x81, 0x01, if point.ber_true { 0x01 } else { 0xff }]);
        }
        if point.only_ca {
            parts.push(vec![0x82, 0x01, if point.ber_true { 0x01 } else { 0xff }]);
        }
        let idp = extension(&[0x55, 0x1d, 0x1c], true, &sequence(parts.iter().map(Vec::as_slice)));
        fields.push(tlv(0xa0, &sequence([idp.as_slice()])));
    }
    let tbs = sequence(fields.iter().map(Vec::as_slice));
    let made = if signed {
        ca_sign(id, &tbs)
    } else {
        Sha256::digest(&tbs).to_vec()
    };
    let value = tlv(0x03, &[&[0u8][..], made.as_slice()].concat());
    sequence([tbs.as_slice(), algorithm.as_slice(), value.as_slice()])
}
