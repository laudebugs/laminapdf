//! Signature validation through the façade ([E10g]): a file signed here validates, a changed byte
//! is a digest mismatch, trust follows the anchors the caller gives, and the browser's two-run
//! flow (record the checks, replay the answers) gives the same reports as the native one.
//!
//! [E10g]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/ongoing/E10g-signature-validation.md
#![cfg(feature = "software-verifier")]
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

use laminapdf::{
    Document, OpenOptions, PdfDate, ReplayVerifier, Sign, SignParams, SignatureIntegrity, SignatureTrust,
    SignatureVerifier, SoftwareSigner, SoftwareVerifier, TrustAnchor, UserSpaceRect, ValidateOptions, VerifyOutcome,
};
use laminapdf_sign::test_support::p256_identity;
use laminapdf_test_fixtures::fixture;

const NOW: i64 = 1_796_083_200;

fn signed() -> (Vec<u8>, Vec<u8>) {
    let id = p256_identity();
    let mut doc = Document::open_bytes(fixture("corpus/hello.pdf"), OpenOptions::default()).unwrap();
    let when: PdfDate = "D:20261130120000Z".parse().unwrap();
    let page = doc.page_info(0).unwrap().id;
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply(vec![laminapdf::Op::from(Sign::new_field(
        page,
        rect,
        "Signature1",
        SignParams::new(when),
    ))])
    .unwrap();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    (doc.sign(&signer).unwrap(), id.certificates.get(1).cloned().unwrap())
}

#[test]
fn a_signed_document_validates_and_a_changed_byte_does_not() {
    let (file, root) = signed();
    let doc = Document::open_bytes(file.clone(), OpenOptions::default()).unwrap();
    let options = ValidateOptions::new(NOW).with_anchors(vec![TrustAnchor::new("test", root)]);
    let [report] = doc
        .validate_signatures(&options, &SoftwareVerifier)
        .unwrap()
        .try_into()
        .unwrap();
    assert!(report.is_valid());
    assert_eq!(report.trust, SignatureTrust::Trusted { source: "test".into() });
    let who = doc
        .signature_signer(report.field.as_ref().unwrap(), &options, &SoftwareVerifier)
        .unwrap();
    assert_eq!(who.certificate.subject, "CN=Lamina test signer");

    let mut tampered = file;
    tampered[20] ^= 1;
    let doc = Document::open_bytes(tampered, OpenOptions::default()).unwrap();
    let [report] = doc
        .validate_signatures(&options, &SoftwareVerifier)
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(report.integrity, SignatureIntegrity::Broken("digest mismatch"));
}

#[test]
fn the_browsers_two_runs_give_the_native_reports() {
    let (file, root) = signed();
    let doc = Document::open_bytes(file, OpenOptions::default()).unwrap();
    let options = ValidateOptions::new(NOW).with_anchors(vec![TrustAnchor::new("test", root)]);
    // The page verifies each listed check (WebCrypto, here the software one) and hands back the answers.
    let checks = doc.signature_checks(&options).unwrap();
    assert!(
        checks.len() >= 3,
        "the signature and the chain's link: {}",
        checks.len()
    );
    let answers = checks
        .iter()
        .map(|c| {
            let answer = match SoftwareVerifier.verify(c) {
                VerifyOutcome::Valid => Some(true),
                VerifyOutcome::Invalid => Some(false),
                _ => None,
            };
            (c.fingerprint(), answer)
        })
        .collect();
    let replay = ReplayVerifier::new(answers);
    let browser = doc.validate_signatures(&options, &replay).unwrap();
    assert!(replay.is_consistent(), "both runs ask the same checks");
    assert_eq!(replay.asked(), checks.len());
    assert_eq!(browser, doc.validate_signatures(&options, &SoftwareVerifier).unwrap());
    // With no answers at all, nothing is valid.
    let empty = doc
        .validate_signatures(&options, &ReplayVerifier::new(Vec::new()))
        .unwrap();
    assert!(empty.iter().all(|r| !r.is_valid()));
}
