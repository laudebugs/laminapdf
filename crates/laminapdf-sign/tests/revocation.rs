//! Revocation data as evidence: OCSP responses and CRLs the CA signed count, with their
//! freshness at the time judged; a forged or stale one does not, and nothing is fetched.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{Document, Origin, Sign, SignParams};
use laminapdf_sign::test_support::{LEAF_SERIAL, OcspAnswer, TestIdentity, crl, ocsp_response, p256_identity};
use laminapdf_sign::{
    RevocationData, RevocationStatus, SignatureReport, SignatureTrust, SoftwareSigner, SoftwareVerifier, TrustAnchor,
    ValidateOptions, sign_document, validate_signatures,
};
use laminapdf_test_fixtures::fixture;

/// 2026-12-01T00:00:00Z.
const NOW: i64 = 1_796_083_200;

fn signed(id: &TestIdentity) -> Vec<u8> {
    let mut doc = Document::open(fixture("corpus/hello.pdf"), Default::default()).unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let when: PdfDate = "D:20261130120000Z".parse().unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(
        Origin::Local,
        [Sign::new_field(page, rect, "Sig", SignParams::new(when)).into()],
    )
    .unwrap();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    sign_document(&mut doc, &signer).unwrap()
}

fn validate(file: &[u8], id: &TestIdentity, revocation: RevocationData) -> SignatureReport {
    let doc = Document::open(file.to_vec(), Default::default()).unwrap();
    let options = ValidateOptions::new(NOW)
        .with_anchors(vec![TrustAnchor::new("test", id.certificates[1].clone())])
        .with_revocation(revocation);
    validate_signatures(&doc, &options, &SoftwareVerifier)
        .unwrap()
        .remove(0)
}

fn crls(list: Vec<u8>) -> RevocationData {
    RevocationData::new(Vec::new(), vec![list])
}

fn ocsp(response: Vec<u8>) -> RevocationData {
    RevocationData::new(vec![response], Vec::new())
}

const FRESH: (&str, &str) = ("261120000000Z", "270101000000Z");

#[test]
fn no_revocation_data_is_not_checked_and_never_good() {
    let id = p256_identity();
    let report = validate(&signed(&id), &id, RevocationData::default());
    assert_eq!(report.revocation, RevocationStatus::NotChecked);
    assert!(matches!(report.trust, SignatureTrust::Trusted { .. }));
}

#[test]
fn a_crl_that_lists_the_signer_revokes_it_and_one_that_does_not_clears_it() {
    let id = p256_identity();
    let file = signed(&id);
    let listed = validate(
        &file,
        &id,
        crls(crl(&id, &[LEAF_SERIAL], "261125000000Z", FRESH.0, FRESH.1)),
    );
    assert_eq!(
        listed.revocation,
        RevocationStatus::Revoked {
            at: Some(1_795_564_800)
        }
    );
    assert_eq!(listed.trust, SignatureTrust::Revoked);
    let clear = validate(&file, &id, crls(crl(&id, &[], "261125000000Z", FRESH.0, FRESH.1)));
    assert_eq!(clear.revocation, RevocationStatus::Good);
    assert!(matches!(clear.trust, SignatureTrust::Trusted { .. }));
}

#[test]
fn an_ocsp_response_says_good_revoked_or_unknown() {
    let id = p256_identity();
    let file = signed(&id);
    let good = validate(&file, &id, ocsp(ocsp_response(&id, OcspAnswer::Good, FRESH.0, FRESH.1)));
    assert_eq!(good.revocation, RevocationStatus::Good);
    let revoked = validate(
        &file,
        &id,
        ocsp(ocsp_response(
            &id,
            OcspAnswer::Revoked("261125000000Z"),
            FRESH.0,
            FRESH.1,
        )),
    );
    assert_eq!(revoked.trust, SignatureTrust::Revoked);
    let unknown = validate(
        &file,
        &id,
        ocsp(ocsp_response(&id, OcspAnswer::Unknown, FRESH.0, FRESH.1)),
    );
    assert_eq!(unknown.revocation, RevocationStatus::Unknown);
    assert!(
        matches!(unknown.trust, SignatureTrust::Trusted { .. }),
        "unknown is not revoked"
    );
}

#[test]
fn a_response_signed_by_another_key_counts_for_nothing() {
    let id = p256_identity();
    let other = p256_identity();
    let file = signed(&id);
    // Same names and serials, another CA's key: a forged "good" must not clear anything, and a
    // forged "revoked" must not revoke.
    let forged = validate(
        &file,
        &id,
        ocsp(ocsp_response(&other, OcspAnswer::Good, FRESH.0, FRESH.1)),
    );
    assert_eq!(forged.revocation, RevocationStatus::NotChecked);
    let forged = validate(
        &file,
        &id,
        crls(crl(&other, &[LEAF_SERIAL], "261125000000Z", FRESH.0, FRESH.1)),
    );
    assert_eq!(forged.revocation, RevocationStatus::NotChecked);
    assert!(matches!(forged.trust, SignatureTrust::Trusted { .. }));
}

#[test]
fn a_stale_or_future_answer_is_not_in_force() {
    let id = p256_identity();
    let file = signed(&id);
    let stale = validate(
        &file,
        &id,
        crls(crl(&id, &[], "261125000000Z", "260101000000Z", "260201000000Z")),
    );
    assert_eq!(stale.revocation, RevocationStatus::NotChecked);
    let future = validate(
        &file,
        &id,
        crls(crl(&id, &[], "261125000000Z", "270101000000Z", "270201000000Z")),
    );
    assert_eq!(future.revocation, RevocationStatus::NotChecked);
}
