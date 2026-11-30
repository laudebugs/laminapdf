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

// ---- a delegated responder, a file's own /DSS, and the browser's two runs ----

use laminapdf_cos::Object;
use laminapdf_sign::test_support::delegated_ocsp_response;
use laminapdf_sign::{
    RecordingVerifier, ReplayVerifier, SignatureVerifier, VerifyOutcome, VerifyRequest, collect_checks,
};
use std::cell::RefCell;

/// Appends an incremental update that adds a `/DSS` with `ocsp` responses and `certs` to the
/// catalog: what a long-term-validation tool does after signing.
fn with_dss(file: &[u8], ocsp: &[Vec<u8>], certs: &[Vec<u8>]) -> Vec<u8> {
    let doc = laminapdf_cos::Document::open(file.to_vec(), laminapdf_cos::OpenOptions::default()).unwrap();
    let root = doc.trailer().get("Root").and_then(Object::as_ref).unwrap();
    let size = u32::try_from(doc.trailer().get("Size").and_then(Object::as_int).unwrap()).unwrap();
    let mut catalog = doc.catalog().unwrap();
    let text = String::from_utf8_lossy(file);
    let prev: usize = text
        .rsplit("startxref")
        .next()
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let mut out = file.to_vec();
    out.push(b'\n');
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    let mut next = size;
    let mut stream = |out: &mut Vec<u8>, data: &[u8]| {
        let num = next;
        next += 1;
        offsets.push((num, out.len()));
        out.extend_from_slice(format!("{num} 0 obj\n<< /Length {} >>\nstream\n", data.len()).as_bytes());
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream\nendobj\n");
        num
    };
    let ocsp_refs: Vec<u32> = ocsp.iter().map(|d| stream(&mut out, d)).collect();
    let cert_refs: Vec<u32> = certs.iter().map(|d| stream(&mut out, d)).collect();
    let list = |refs: &[u32]| refs.iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
    let dss = next;
    offsets.push((dss, out.len()));
    out.extend_from_slice(
        format!(
            "{dss} 0 obj\n<< /OCSPs [{}] /Certs [{}] >>\nendobj\n",
            list(&ocsp_refs),
            list(&cert_refs)
        )
        .as_bytes(),
    );
    catalog.insert("DSS", Object::Ref(laminapdf_cos::ObjRef::new(dss, 0)));
    offsets.push((root.num, out.len()));
    out.extend_from_slice(format!("{} 0 obj\n", root.num).as_bytes());
    out.extend_from_slice(&Object::Dict(catalog).to_bytes());
    out.extend_from_slice(b"\nendobj\n");
    offsets.sort_unstable();
    let xref = out.len();
    out.extend_from_slice(b"xref\n");
    for (num, at) in &offsets {
        out.extend_from_slice(format!("{num} 1\n{at:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {} 0 R /Prev {prev} >>\nstartxref\n{xref}\n%%EOF\n",
            dss + 1,
            root.num
        )
        .as_bytes(),
    );
    out
}

fn report_of(file: &[u8], id: &TestIdentity, options: &ValidateOptions) -> SignatureReport {
    let _ = id;
    let doc = Document::open(file.to_vec(), Default::default()).unwrap();
    validate_signatures(&doc, options, &SoftwareVerifier).unwrap().remove(0)
}

fn anchored_options(id: &TestIdentity) -> ValidateOptions {
    ValidateOptions::new(NOW).with_anchors(vec![TrustAnchor::new("test", id.certificates[1].clone())])
}

#[test]
fn the_revocation_data_in_a_files_own_dss_counts_and_a_delegated_responders_answer_too() {
    let id = p256_identity();
    let file = signed(&id);
    let good = delegated_ocsp_response(&id, OcspAnswer::Good, FRESH.0, FRESH.1);
    // In the file's DSS only: no option carries it.
    let with = with_dss(&file, &[good], &[]);
    let report = report_of(&with, &id, &anchored_options(&id));
    assert_eq!(report.revocation, RevocationStatus::Good);
    assert!(
        report.is_valid(),
        "an update that only adds a DSS leaves the signature valid"
    );
    // The same data given as an option, then a delegated responder that says revoked.
    let revoked = delegated_ocsp_response(&id, OcspAnswer::Revoked("261125000000Z"), FRESH.0, FRESH.1);
    let report = report_of(&file, &id, &anchored_options(&id).with_revocation(ocsp(revoked)));
    assert_eq!(report.trust, SignatureTrust::Revoked);
    // Without the file's DSS and with nothing given, nothing is known.
    assert_eq!(
        report_of(&file, &id, &anchored_options(&id)).revocation,
        RevocationStatus::NotChecked
    );
}

/// Records what the software verifier is asked, in order.
struct Spy(RefCell<Vec<VerifyRequest>>);

impl SignatureVerifier for Spy {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        self.0.borrow_mut().push(request.clone());
        SoftwareVerifier.verify(request)
    }
}

fn answers(checks: &[VerifyRequest]) -> Vec<([u8; 32], Option<bool>)> {
    checks
        .iter()
        .map(|c| {
            let answer = match SoftwareVerifier.verify(c) {
                VerifyOutcome::Valid => Some(true),
                VerifyOutcome::Invalid => Some(false),
                _ => None,
            };
            (c.fingerprint(), answer)
        })
        .collect()
}

/// The checks the page is asked to make are the ones the native run makes, in order, and replaying
/// the page's answers gives the native reports: with a delegated responder, whose answer for the
/// issuer is "no", the replay used to ask one check more than was listed and shift every later
/// answer by one.
#[test]
fn the_browsers_checks_are_the_natives_in_order_and_a_delegated_responder_does_not_shift_them() {
    let id = p256_identity();
    let delegated = delegated_ocsp_response(&id, OcspAnswer::Good, FRESH.0, FRESH.1);
    let options = anchored_options(&id).with_revocation(ocsp(delegated));
    for file in [signed(&id), with_dss(&signed(&id), &[], &[])] {
        let doc = Document::open(file.clone(), Default::default()).unwrap();
        let listed = collect_checks(&doc, &options).unwrap();
        let spy = Spy(RefCell::new(Vec::new()));
        let native = validate_signatures(&doc, &options, &spy).unwrap();
        let seen = spy.0.into_inner();
        assert_eq!(
            listed.iter().map(VerifyRequest::fingerprint).collect::<Vec<_>>(),
            seen.iter().map(VerifyRequest::fingerprint).collect::<Vec<_>>()
        );
        assert!(
            listed.len() >= 4,
            "the signature, the chain link and both responder candidates"
        );
        let replay = ReplayVerifier::new(answers(&listed));
        let browser = validate_signatures(&doc, &options, &replay).unwrap();
        assert!(replay.is_consistent());
        assert_eq!(browser, native);
        assert_eq!(browser[0].revocation, RevocationStatus::Good);
    }
}

#[test]
fn answers_for_another_file_or_in_another_order_are_refused_not_matched_by_position() {
    let id = p256_identity();
    let other = p256_identity();
    let (a, b) = (signed(&id), signed(&other));
    let options = anchored_options(&id);
    let open = |f: &[u8]| Document::open(f.to_vec(), Default::default()).unwrap();
    let for_a = answers(&collect_checks(&open(&a), &options).unwrap());
    // B's checks differ (another signature value): A's answers do not fit.
    let replay = ReplayVerifier::new(for_a.clone());
    let _ = validate_signatures(&open(&b), &options, &replay).unwrap();
    assert!(!replay.is_consistent());
    // Swapped, shortened and lengthened lists are refused too.
    let mut swapped = for_a.clone();
    swapped.swap(0, 1);
    let mut longer = for_a.clone();
    longer.push(([0; 32], Some(true)));
    for list in [swapped, for_a[..for_a.len() - 1].to_vec(), longer] {
        let replay = ReplayVerifier::new(list);
        let _ = validate_signatures(&open(&a), &options, &replay).unwrap();
        assert!(!replay.is_consistent());
    }
    // A recorder lists the same checks as the spy saw, and answers "valid" only to record.
    let recorder = RecordingVerifier::new();
    let _ = validate_signatures(&open(&a), &options, &recorder).unwrap();
    assert_eq!(
        recorder.into_requests().len(),
        collect_checks(&open(&a), &options).unwrap().len()
    );
}

// ---- junk cannot push genuine revocation data out ----

const JUNK_WARNING: &str =
    "more revocation data was given than one validation reads, or it took too much work: some was not read";

fn junk(count: u8) -> Vec<Vec<u8>> {
    (0..count).map(|i| vec![0x30, 0x01, i]).collect()
}

/// Forty blobs that are no OCSP response, ahead of the caller's genuine "revoked": they fail to
/// parse and take no room, so the verdict is still Revoked. They used to fill the 32 places and
/// turn it into a trusted signature with no revocation data and no word of it.
#[test]
fn junk_ahead_of_a_genuine_revoked_response_does_not_hide_it() {
    let id = p256_identity();
    let file = signed(&id);
    let revoked = ocsp_response(&id, OcspAnswer::Revoked("261125000000Z"), FRESH.0, FRESH.1);
    let mut list = junk(40);
    list.push(revoked.clone());
    let report = report_of(
        &file,
        &id,
        &anchored_options(&id).with_revocation(RevocationData::new(list, Vec::new())),
    );
    assert_eq!(report.trust, SignatureTrust::Revoked);
    assert!(
        !report.warnings.contains(&JUNK_WARNING),
        "junk is skipped, not dropped: {:?}",
        report.warnings
    );
    // The same junk in the file's own DSS, the caller's response given as an option.
    let dss = with_dss(&file, &junk(40), &[]);
    let report = report_of(&dss, &id, &anchored_options(&id).with_revocation(ocsp(revoked)));
    assert_eq!(report.trust, SignatureTrust::Revoked);
}

/// More genuine responses than the limit: the caller's come first and the file's have a budget of
/// their own, and the reports say that some were not read.
#[test]
fn data_left_out_by_the_limit_is_said_so_and_the_callers_comes_first() {
    let id = p256_identity();
    let file = signed(&id);
    let revoked = ocsp_response(&id, OcspAnswer::Revoked("261125000000Z"), FRESH.0, FRESH.1);
    // 40 distinct good responses in the DSS (thisUpdate differs), the caller's revoked one.
    let many: Vec<Vec<u8>> = (0..40)
        .map(|i| ocsp_response(&id, OcspAnswer::Good, &format!("2611200000{i:02}Z"), FRESH.1))
        .collect();
    let dss = with_dss(&file, &many, &[]);
    let report = report_of(&dss, &id, &anchored_options(&id).with_revocation(ocsp(revoked)));
    assert_eq!(report.trust, SignatureTrust::Revoked, "the caller's data is read first");
    assert!(report.warnings.contains(&JUNK_WARNING), "{:?}", report.warnings);
}

// ---- a file cannot use up what the caller's data needs, and partial evidence clears nothing ----

use laminapdf_sign::test_support::{large_crl, work_flood};

const UNREAD_WARNING: &str =
    "some revocation data could not be read: it is no OCSP response or CRL this validator accepts";

/// A DSS of 32 responses of 1,024 answers beside 62 certificates with 64 KB keys, which used to spend
/// the whole work budget while the file's OCSP data was read, before the caller's CRLs.
fn flooded(file: &[u8], extra: &[Vec<u8>]) -> Vec<u8> {
    let (certs, mut responses) = work_flood(32, 62, 64_000);
    responses.extend_from_slice(extra);
    with_dss(file, &responses, &certs)
}

#[test]
fn a_file_that_spends_its_whole_budget_does_not_hide_the_callers_revoking_crl() {
    let id = p256_identity();
    let file = signed(&id);
    let revoking = crl(&id, &[LEAF_SERIAL], "261125000000Z", FRESH.0, FRESH.1);
    let report = report_of(
        &flooded(&file, &[]),
        &id,
        &anchored_options(&id).with_revocation(crls(revoking)),
    );
    assert_eq!(report.trust, SignatureTrust::Revoked, "{:?}", report.warnings);
}

#[test]
fn a_good_answer_among_more_data_than_is_read_is_not_good() {
    let id = p256_identity();
    let file = signed(&id);
    // The signer plants its own "good" in the DSS, among the flood.
    let planted = ocsp_response(&id, OcspAnswer::Good, FRESH.0, FRESH.1);
    let report = report_of(
        &flooded(&file, std::slice::from_ref(&planted)),
        &id,
        &anchored_options(&id),
    );
    assert!(report.warnings.contains(&JUNK_WARNING), "{:?}", report.warnings);
    assert_eq!(report.revocation, RevocationStatus::NotChecked);
    // The same answer with nothing wrong is believed.
    let report = report_of(&with_dss(&file, &[planted], &[]), &id, &anchored_options(&id));
    assert_eq!(report.revocation, RevocationStatus::Good);
}

#[test]
fn a_crl_of_thousands_of_entries_revokes_the_signer_and_a_corrupt_one_is_said_to_be_unread() {
    let id = p256_identity();
    let file = signed(&id);
    let big = large_crl(&id, 5_000);
    assert!(big.len() > 40_000);
    let report = report_of(&file, &id, &anchored_options(&id).with_revocation(crls(big)));
    assert_eq!(report.trust, SignatureTrust::Revoked);
    // Not a CRL at all: the caller is told, and nothing is cleared.
    let report = report_of(
        &file,
        &id,
        &anchored_options(&id).with_revocation(crls(vec![0x30, 0x02, 1, 2])),
    );
    assert!(report.warnings.contains(&UNREAD_WARNING), "{:?}", report.warnings);
    assert_eq!(report.revocation, RevocationStatus::NotChecked);
}

// ---- lists a validator cannot read to the end, and lists with a scope ----

use laminapdf_sign::test_support::{DistributionPoint, LeafAt, big_crl};

/// The caller's CRL lists 2.1 million serial numbers and the signer last: more than the work budget
/// reads. The file's DSS holds a current "good" for the signer. Partial evidence clears nothing, so
/// the signer is not called good; it used to be, with only a note that something could not be read.
#[test]
fn a_crl_too_long_to_read_leaves_a_good_answer_beside_it_unbelieved() {
    let id = p256_identity();
    let file = signed(&id);
    let good = ocsp_response(&id, OcspAnswer::Good, FRESH.0, FRESH.1);
    let dss = with_dss(&file, &[good], &[]);
    let long = big_crl(&id, 2_100_000, LeafAt::Last, true, None);
    let report = report_of(&dss, &id, &anchored_options(&id).with_revocation(crls(long)));
    assert_ne!(report.revocation, RevocationStatus::Good);
    assert_eq!(report.revocation, RevocationStatus::NotChecked);
    assert!(report.warnings.contains(&JUNK_WARNING), "{:?}", report.warnings);
}

/// A partitioned CA's CRL carries a critical `issuingDistributionPoint` (RFC 5280 requires it).
/// One that lists the signer revokes it; one for CA certificates only does not clear an end entity.
#[test]
fn a_critical_distribution_point_does_not_make_a_crl_unusable_and_its_scope_is_kept() {
    let id = p256_identity();
    let file = signed(&id);
    let users = Some(DistributionPoint {
        only_user: true,
        only_ca: false,
        ber_true: false,
    });
    let revoking = big_crl(&id, 20, LeafAt::Last, true, users);
    let report = report_of(&file, &id, &anchored_options(&id).with_revocation(crls(revoking)));
    assert_eq!(report.trust, SignatureTrust::Revoked);
    assert!(!report.warnings.contains(&UNREAD_WARNING), "{:?}", report.warnings);
    let cas = Some(DistributionPoint {
        only_user: false,
        only_ca: true,
        ber_true: false,
    });
    let silent = big_crl(&id, 20, LeafAt::Nowhere, true, cas);
    let report = report_of(&file, &id, &anchored_options(&id).with_revocation(crls(silent)));
    assert_eq!(
        report.revocation,
        RevocationStatus::NotChecked,
        "a list for CAs says nothing of an end entity"
    );
    let covering = big_crl(&id, 20, LeafAt::Nowhere, true, users);
    let report = report_of(&file, &id, &anchored_options(&id).with_revocation(crls(covering)));
    assert_eq!(report.revocation, RevocationStatus::Good);
}
