//! A certificate as the certificate viewer shows it ([`CertificateInfo`]).

use sha2::{Digest as _, Sha256};

use crate::report::{CertificateInfo, RevocationStatus};
use crate::x509::{Certificate, KeyKind, dotted, hex, name_to_string};

const USAGES: [(u16, &str); 9] = [
    (0x8000, "digitalSignature"),
    (0x4000, "nonRepudiation"),
    (0x2000, "keyEncipherment"),
    (0x1000, "dataEncipherment"),
    (0x0800, "keyAgreement"),
    (0x0400, "keyCertSign"),
    (0x0200, "cRLSign"),
    (0x0100, "encipherOnly"),
    (0x0080, "decipherOnly"),
];

fn key_name(key: KeyKind) -> String {
    match key {
        KeyKind::Rsa(bits) => format!("RSA {bits}"),
        KeyKind::EcP256 => "ECDSA P-256".to_owned(),
        KeyKind::EcP384 => "ECDSA P-384".to_owned(),
        KeyKind::Ed25519 => "Ed25519".to_owned(),
        KeyKind::Other => "other".to_owned(),
    }
}

/// The viewer's data for `cert`, with what revocation data says of it.
pub(crate) fn describe(cert: &Certificate<'_>, revocation: RevocationStatus) -> CertificateInfo {
    CertificateInfo {
        subject: name_to_string(cert.subject),
        issuer: name_to_string(cert.issuer),
        serial: hex(cert.serial),
        not_before: cert.not_before,
        not_after: cert.not_after,
        key: key_name(cert.key),
        key_usage: cert
            .key_usage
            .map(|u| USAGES.iter().filter(|(bit, _)| u & bit != 0).map(|(_, n)| *n).collect())
            .unwrap_or_default(),
        extended_key_usage: cert.ext_key_usage.iter().map(|o| dotted(o)).collect(),
        fingerprint: hex(&Sha256::digest(cert.der)),
        der: cert.der.to_vec(),
        ca: matches!(cert.basic_constraints, Some((true, _))),
        ocsp_urls: cert.ocsp_urls.clone(),
        crl_urls: cert.crl_urls.clone(),
        revocation,
    }
}
