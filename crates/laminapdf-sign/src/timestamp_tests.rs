//! Timestamp tokens as validation sees them: one a timestamp authority made counts for the time,
//! one the signer made of its own certificate does not, and trailers that are no revision end.

use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{Document, Origin, Sign, SignParams};
use p256::ecdsa::SigningKey;
use p256::elliptic_curve::Generate;
use p256::pkcs8::DecodePrivateKey;
use sha2::{Digest, Sha256};
use signature::Signer as _;

use crate::asn1::{children, octets, oid, read, sequence, set_of, small, tlv, unsigned};
use crate::report::{SignatureTrust, SigningTime, TrustAnchor, ValidateOptions};
use crate::signed_data::{self, ID_TST_INFO, TIMESTAMP_TOKEN};
use crate::test_support::{TestIdentity, ca_issued_certificate, p256_identity, time_stamping_usage};
use crate::verify::SoftwareVerifier;
use crate::x509::Certificate;

const SHA256_ID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
const ECDSA_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const CONTENT_TYPE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
const MESSAGE_DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
const SIGNING_CERTIFICATE_V2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f];
const ID_SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
/// 2026-12-01T00:00:00Z, and the first second after the test certificates' validity.
const NOW: i64 = 1_796_083_200;
const AFTER_EXPIRY: i64 = 2_556_144_000;

fn attribute(kind: &[u8], value: Vec<u8>) -> Vec<u8> {
    sequence([oid(kind).as_slice(), set_of(vec![value]).as_slice()])
}

/// An RFC 3161 token over `imprinted`, signed by `key` whose certificate is `cert`; the token
/// names the certificate (`signing-certificate-v2`) when `bind` is set.
fn token(key: &SigningKey, cert: &[u8], imprinted: &[u8], gen_time: &str, bind: bool) -> Vec<u8> {
    let sha256 = sequence([oid(SHA256_ID).as_slice()]);
    let info = sequence([
        small(1).as_slice(),
        oid(&[0x2a, 0x03, 0x04]).as_slice(),
        sequence([sha256.as_slice(), octets(&Sha256::digest(imprinted)).as_slice()]).as_slice(),
        small(5).as_slice(),
        tlv(0x18, gen_time.as_bytes()).as_slice(),
    ]);
    let mut attributes = vec![
        attribute(CONTENT_TYPE, oid(ID_TST_INFO)),
        attribute(MESSAGE_DIGEST, octets(&Sha256::digest(&info))),
    ];
    if bind {
        let ess = sequence([octets(&Sha256::digest(cert)).as_slice()]);
        attributes.push(attribute(
            SIGNING_CERTIFICATE_V2,
            sequence([sequence([ess.as_slice()]).as_slice()]),
        ));
    }
    attributes.sort();
    let content = attributes.concat();
    let value: p256::ecdsa::Signature = key.sign(&tlv(0x31, &content));
    let parsed = Certificate::parse(cert).unwrap();
    let info_signer = sequence([
        small(1).as_slice(),
        sequence([parsed.issuer, unsigned(parsed.serial).as_slice()]).as_slice(),
        sha256.as_slice(),
        tlv(0xa0, &content).as_slice(),
        sequence([oid(ECDSA_SHA256).as_slice()]).as_slice(),
        octets(value.to_der().as_bytes()).as_slice(),
    ]);
    let data = sequence([
        small(3).as_slice(),
        set_of(vec![sha256]).as_slice(),
        sequence([oid(ID_TST_INFO).as_slice(), tlv(0xa0, &octets(&info)).as_slice()]).as_slice(),
        tlv(0xa0, cert).as_slice(),
        tlv(0x31, &info_signer).as_slice(),
    ]);
    sequence([oid(ID_SIGNED_DATA).as_slice(), tlv(0xa0, &data).as_slice()])
}

/// `file` with `token` added to its last signature's CMS as the unsigned `timestampToken`
/// attribute: `/Contents` is outside what the signature covers, so the signature stays valid.
fn stamped(file: &[u8], token: &[u8]) -> Vec<u8> {
    let key = file.windows(11).rposition(|w| w == b"/Contents <").unwrap() + 10;
    let close = key + file[key..].iter().position(|b| *b == b'>').unwrap();
    let hex = &file[key + 1..close];
    let cms: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(std::str::from_utf8(&hex[2 * i..2 * i + 2]).unwrap(), 16).unwrap())
        .collect();
    let (info, _) = read(&cms).unwrap();
    let top = children(info.content).unwrap();
    let body = read(top[1].content).unwrap().0;
    let mut parts: Vec<Vec<u8>> = children(body.content)
        .unwrap()
        .iter()
        .map(|e| e.whole.to_vec())
        .collect();
    let infos = read(parts.last().unwrap()).unwrap().0;
    let old = children(infos.content).unwrap()[0];
    let attribute = attribute(TIMESTAMP_TOKEN, token.to_vec());
    let new = tlv(0x30, &[old.content, tlv(0xa1, &attribute).as_slice()].concat());
    *parts.last_mut().unwrap() = tlv(0x31, &new);
    let data = tlv(0x30, &parts.concat());
    let cms = sequence([top[0].whole, tlv(0xa0, &data).as_slice()]);
    assert!(cms.len() * 2 <= hex.len(), "the placeholder holds the token");
    let mut out = file.to_vec();
    let digits: String = cms
        .iter()
        .map(|b| format!("{b:02x}"))
        .chain(std::iter::repeat_n("00".to_owned(), hex.len() / 2 - cms.len()))
        .collect();
    out[key + 1..close].copy_from_slice(digits.as_bytes());
    out
}

fn signed(id: &TestIdentity) -> Vec<u8> {
    let mut doc = Document::open(
        laminapdf_test_fixtures::fixture("corpus/hello.pdf"),
        laminapdf_cos::OpenOptions::default(),
    )
    .unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let when: PdfDate = "D:20261130120000Z".parse().unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let params = SignParams::new(when).with_reserve(8192);
    doc.apply_all(
        Origin::Local,
        [Sign::new_field(page, rect, "Signature1", params).into()],
    )
    .unwrap();
    let signer = crate::SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    crate::sign_document(&mut doc, &signer).unwrap()
}

fn validate(file: &[u8], id: &TestIdentity, now: i64) -> crate::SignatureReport {
    let doc = Document::open(file.to_vec(), laminapdf_cos::OpenOptions::default()).unwrap();
    let options = ValidateOptions::new(now).with_anchors(vec![TrustAnchor::new("ca", id.certificates[1].clone())]);
    crate::validate_signatures(&doc, &options, &SoftwareVerifier)
        .unwrap()
        .remove(0)
}

/// The signature value of the file's last signature: what a timestamp is over.
fn signature_value(file: &[u8]) -> Vec<u8> {
    let key = file.windows(11).rposition(|w| w == b"/Contents <").unwrap() + 10;
    let close = key + file[key..].iter().position(|b| *b == b'>').unwrap();
    let hex = &file[key + 1..close];
    let cms: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(std::str::from_utf8(&hex[2 * i..2 * i + 2]).unwrap(), 16).unwrap())
        .collect();
    signed_data::parse(&cms).unwrap().signer.signature.to_vec()
}

#[test]
fn a_token_the_signer_made_of_its_own_certificate_does_not_rescue_an_expired_signer() {
    let id = p256_identity();
    let file = signed(&id);
    let signer_key = SigningKey::from_pkcs8_der(&id.pkcs8).unwrap();
    let own = token(
        &signer_key,
        &id.certificates[0],
        &signature_value(&file),
        "20261130130000Z",
        true,
    );
    let forged = stamped(&file, &own);
    // Long after the certificates expired, the signer's certificate is expired; a "timestamp"
    // from that same certificate, which is no time-stamping authority, must not change that.
    assert_eq!(validate(&file, &id, AFTER_EXPIRY).trust, SignatureTrust::Expired);
    let report = validate(&forged, &id, AFTER_EXPIRY);
    assert!(report.is_valid());
    assert_eq!(report.trust, SignatureTrust::Expired);
    assert!(matches!(report.time, SigningTime::Claimed { .. }), "{:?}", report.time);
    assert!(
        report.warnings.iter().any(|w| w.contains("not a timestamp authority")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_token_from_a_timestamp_authority_the_anchor_vouches_for_gives_the_time() {
    let id = p256_identity();
    let file = signed(&id);
    let tsa_key = SigningKey::generate();
    let tsa = ca_issued_certificate(&id, &tsa_key, "Lamina test TSA", Some((&time_stamping_usage(), true)));
    let good = stamped(
        &file,
        &token(&tsa_key, &tsa, &signature_value(&file), "20261130130000Z", true),
    );
    let report = validate(&good, &id, AFTER_EXPIRY);
    // Judged when the authority stamped, the signer's certificate was valid.
    assert!(
        matches!(report.trust, SignatureTrust::Trusted { .. }),
        "{:?} {:?}",
        report.trust,
        report.warnings
    );
    assert!(
        matches!(
            report.time,
            SigningTime::Timestamp {
                unix: 1_796_043_600,
                ..
            }
        ),
        "{:?}",
        report.time
    );
    // The same token without the certificate binding, or from a certificate without the usage.
    let unbound = stamped(
        &file,
        &token(&tsa_key, &tsa, &signature_value(&file), "20261130130000Z", false),
    );
    assert_eq!(validate(&unbound, &id, AFTER_EXPIRY).trust, SignatureTrust::Expired);
    let plain = ca_issued_certificate(&id, &tsa_key, "Lamina test TSA", None);
    let no_usage = stamped(
        &file,
        &token(&tsa_key, &plain, &signature_value(&file), "20261130130000Z", true),
    );
    assert_eq!(validate(&no_usage, &id, AFTER_EXPIRY).trust, SignatureTrust::Expired);
    let _ = NOW;
}

/// `file` made a document timestamp: its sub-filter `ETSI.RFC3161` and `/Contents` the token that
/// `make` builds over the two signed ranges, as an authority stamps a document.
fn document_timestamp(file: &[u8], make: impl FnOnce(&[u8]) -> Vec<u8>) -> Vec<u8> {
    let (from, to) = (b"/ETSI.CAdES.detached".as_slice(), b"/ETSI.RFC3161       ".as_slice());
    let at = file
        .windows(from.len())
        .position(|w| w == from)
        .expect("a PAdES sub-filter");
    let mut out = file.to_vec();
    out[at..at + from.len()].copy_from_slice(to);
    let key = out.windows(11).rposition(|w| w == b"/Contents <").unwrap() + 10;
    let close = key + out[key..].iter().position(|b| *b == b'>').unwrap();
    let ranges = [&out[..key], &out[close + 1..]].concat();
    let token = make(&ranges);
    assert!(token.len() * 2 < close - key, "the placeholder holds the token");
    let digits: String = token
        .iter()
        .map(|b| format!("{b:02x}"))
        .chain(std::iter::repeat_n(
            "00".to_owned(),
            (close - key - 1) / 2 - token.len(),
        ))
        .collect();
    out[key + 1..close].copy_from_slice(digits.as_bytes());
    out
}

#[test]
fn a_document_timestamp_needs_a_certificate_that_says_it_stamps_time_and_a_token_that_names_it() {
    let id = p256_identity();
    let file = signed(&id);
    let tsa_key = SigningKey::generate();
    let stamp = |cert: &[u8], key: &SigningKey, bind: bool| {
        let stamped = document_timestamp(&file, |ranges| token(key, cert, ranges, "20261130130000Z", bind));
        validate(&stamped, &id, NOW)
    };
    let with = |usage: Option<(&[u8], bool)>| ca_issued_certificate(&id, &tsa_key, "Lamina test TSA", usage);

    let good = stamp(&with(Some((&time_stamping_usage(), true))), &tsa_key, true);
    assert!(good.is_valid(), "{good:?}");
    assert!(matches!(good.trust, SignatureTrust::Trusted { .. }), "{:?}", good.trust);
    assert!(matches!(good.time, SigningTime::Timestamp { .. }), "{:?}", good.time);

    let signer_key = SigningKey::from_pkcs8_der(&id.pkcs8).unwrap();
    let refused = [
        (
            "the signer's own certificate",
            stamp(&id.certificates[0], &signer_key, true),
        ),
        ("no extended key usage", stamp(&with(None), &tsa_key, true)),
        (
            "a usage that is not critical",
            stamp(&with(Some((&time_stamping_usage(), false))), &tsa_key, true),
        ),
        (
            "a token that does not name the certificate",
            stamp(&with(Some((&time_stamping_usage(), true))), &tsa_key, false),
        ),
    ];
    for (why, report) in refused {
        assert!(!report.is_valid(), "{why}: {report:?}");
        assert!(
            matches!(report.cryptography, crate::CryptoVerdict::Invalid(_)),
            "{why}: {:?}",
            report.cryptography
        );
    }
}
