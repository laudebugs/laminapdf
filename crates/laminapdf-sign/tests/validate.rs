//! Validating the signatures lamina makes: intact and valid, then each way to break one, and the
//! trust, time and coverage answers around them.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{Document, Origin, Sign, SignParams};
use laminapdf_sign::test_support::{TestIdentity, p256_identity, p384_identity};
use laminapdf_sign::{
    CryptoVerdict, SignatureCoverage, SignatureIntegrity, SignatureReport, SignatureTrust, SigningTime, SoftwareSigner,
    SoftwareVerifier, TrustAnchor, ValidateOptions, sign_document, validate_signatures,
};
use laminapdf_test_fixtures::fixture;

/// 2026-12-01T00:00:00Z.
const NOW: i64 = 1_796_083_200;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn sign(file: &str, field: &str, id: &TestIdentity) -> Vec<u8> {
    let mut doc = Document::open(fixture(file), Default::default()).unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(
        Origin::Local,
        [Sign::new_field(page, rect, field, SignParams::new(when())).into()],
    )
    .unwrap();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    sign_document(&mut doc, &signer).unwrap()
}

fn validate(bytes: &[u8], options: &ValidateOptions) -> Vec<SignatureReport> {
    let doc = Document::open(bytes.to_vec(), Default::default()).unwrap();
    validate_signatures(&doc, options, &SoftwareVerifier).unwrap()
}

fn anchored(id: &TestIdentity) -> ValidateOptions {
    ValidateOptions::new(NOW).with_anchors(vec![TrustAnchor::new("the test CA", id.certificates[1].clone())])
}

/// capability: F.04 core read
#[test]
fn a_signature_lamina_made_is_intact_and_valid_and_covers_the_whole_file() {
    for id in [p256_identity(), p384_identity()] {
        let file = sign("corpus/hello.pdf", "Signature1", &id);
        let [report] = validate(&file, &ValidateOptions::new(NOW)).try_into().unwrap();
        assert_eq!(report.integrity, SignatureIntegrity::Intact);
        assert!(matches!(report.cryptography, CryptoVerdict::Valid { .. }), "{report:?}");
        assert!(report.is_valid());
        assert_eq!(report.coverage, SignatureCoverage::WholeFile);
        // What changed after it is not analysed yet, and is never reported as `None`.
        assert_eq!(report.modifications, laminapdf_sign::ModificationLevel::NotChecked);
        assert_eq!(report.field_name.as_deref(), Some("Signature1"));
        assert_eq!(report.time, SigningTime::Claimed { unix: 1_796_040_000 });
        assert!(report.code().is_none());
        assert_eq!(report.signer.unwrap().certificate.subject, "CN=Lamina test signer");
    }
}

#[test]
fn trust_is_never_assumed_an_empty_store_is_untrusted_and_the_ca_makes_it_trusted() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let none = validate(&file, &ValidateOptions::new(NOW)).remove(0);
    assert_eq!(none.trust, SignatureTrust::Untrusted("no trust anchors were given"));
    assert!(none.is_valid(), "valid is not trusted");
    let trusted = validate(&file, &anchored(&id)).remove(0);
    assert_eq!(
        trusted.trust,
        SignatureTrust::Trusted {
            source: "the test CA".into()
        }
    );
    assert_eq!(trusted.signer.unwrap().chain.len(), 2);
    // Another CA's anchor does not vouch.
    let other = validate(&file, &anchored(&p256_identity())).remove(0);
    assert!(matches!(other.trust, SignatureTrust::Untrusted(_)), "{:?}", other.trust);
}

#[test]
fn a_certificate_is_judged_at_the_time_the_caller_gives() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let before = anchored(&id).with_now(1_500_000_000);
    assert_eq!(validate(&file, &before).remove(0).trust, SignatureTrust::Expired);
    let after = anchored(&id).with_now(4_000_000_000);
    assert_eq!(validate(&file, &after).remove(0).trust, SignatureTrust::Expired);
}

/// capability: F.04 core read
#[test]
fn a_changed_byte_inside_the_byte_range_is_a_digest_mismatch() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let mut tampered = file;
    let at = tampered.windows(5).position(|w| w == b"%PDF-").unwrap() + 20;
    tampered[at] ^= 0x01;
    let report = validate(&tampered, &ValidateOptions::new(NOW)).remove(0);
    assert_eq!(report.integrity, SignatureIntegrity::Broken("digest mismatch"));
    assert!(!report.is_valid());
}

#[test]
fn bytes_appended_after_the_signature_leave_it_valid_and_report_what_is_uncovered() {
    let id = p256_identity();
    let mut file = sign("corpus/hello.pdf", "Signature1", &id);
    file.extend_from_slice(b"\n% appended\n");
    let report = validate(&file, &ValidateOptions::new(NOW)).remove(0);
    assert!(report.is_valid());
    let SignatureCoverage::EarlierRevision { uncovered_bytes } = report.coverage else {
        panic!("{:?}", report.coverage)
    };
    assert_eq!(uncovered_bytes, 12);
}

#[test]
fn a_truncated_file_is_malformed_never_valid() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    for cut in [file.len() - 3, file.len() - 200] {
        let Ok(doc) = Document::open(file[..cut].to_vec(), Default::default()) else {
            continue;
        };
        for report in validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap_or_default() {
            assert!(!report.is_valid(), "{report:?}");
        }
    }
}

#[test]
fn a_changed_signature_value_is_not_valid() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let mut tampered = file;
    let start = tampered.windows(11).rposition(|w| w == b"/Contents <").unwrap() + 11;
    let end = start + tampered[start..].iter().position(|b| *b == b'>').unwrap();
    // Walk back over the zero padding to the last real digit: the end of the signature value.
    let mut at = end - 1;
    while tampered[at] == b'0' {
        at -= 1;
    }
    tampered[at] = if tampered[at] == b'1' { b'2' } else { b'1' };
    let report = validate(&tampered, &ValidateOptions::new(NOW)).remove(0);
    assert!(!report.is_valid(), "{report:?}");
}

/// capability: F.07 core read
#[test]
fn the_signer_and_the_chain_behind_them_are_there_for_the_certificate_viewer() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let report = validate(&file, &anchored(&id)).remove(0);
    let signer = report.signer.unwrap();
    let leaf = &signer.certificate;
    assert_eq!(
        (leaf.subject.as_str(), leaf.issuer.as_str()),
        ("CN=Lamina test signer", "CN=Lamina test CA")
    );
    assert_eq!(leaf.serial, "02");
    assert_eq!(leaf.key, "ECDSA P-256");
    assert_eq!(leaf.key_usage, ["digitalSignature"]);
    assert!(!leaf.ca && signer.chain.last().unwrap().ca);
    assert_eq!(leaf.fingerprint.len(), 64);
    assert_eq!(leaf.der, id.certificates[0]);
    assert_eq!(
        signer.chain.iter().map(|c| c.der.clone()).collect::<Vec<_>>(),
        id.certificates
    );
    assert!(leaf.not_before < leaf.not_after);
}

// ---- chains through constraints a validator does not process ----

use laminapdf_sign::test_support::{NAME_CONSTRAINTS, elsewhere_only_constraint, p256_sub_ca_identity};

fn judged(id: &TestIdentity) -> SignatureTrust {
    let file = sign("corpus/hello.pdf", "Signature1", id);
    let options = ValidateOptions::new(NOW).with_anchors(vec![TrustAnchor::new("root", id.certificates[2].clone())]);
    validate(&file, &options).remove(0).trust
}

/// A critical `nameConstraints` on a sub-CA that permits only `CN=Elsewhere`, which the end
/// entity is not under: a validator that skips the extension would trust the chain.
#[test]
fn a_critical_constraint_the_validator_does_not_process_makes_the_chain_untrusted() {
    assert_eq!(
        judged(&p256_sub_ca_identity(None)),
        SignatureTrust::Trusted { source: "root".into() },
        "the same chain without the extension is trusted"
    );
    let constrained = p256_sub_ca_identity(Some((NAME_CONSTRAINTS, true, &elsewhere_only_constraint())));
    assert_eq!(
        judged(&constrained),
        SignatureTrust::Untrusted("a certificate on the chain has a critical extension that is not understood")
    );
    // Not critical, a constraint may be ignored (RFC 5280 §4.2).
    let advisory = p256_sub_ca_identity(Some((NAME_CONSTRAINTS, false, &elsewhere_only_constraint())));
    assert!(matches!(judged(&advisory), SignatureTrust::Trusted { .. }));
}

/// capability: F.04 core read
#[test]
fn a_planted_certificate_with_the_signers_name_and_serial_does_not_unseat_the_signers_own() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    // Another key's certificate with the same issuer name and serial, given as extra.
    let planted = p256_identity().certificates[0].clone();
    let options = anchored(&id).with_certificates(vec![planted]);
    let report = validate(&file, &options).remove(0);
    assert!(report.is_valid(), "{report:?}");
    assert!(matches!(report.trust, SignatureTrust::Trusted { .. }));
}

#[test]
fn the_unsigned_decoy_of_a_file_full_of_certificates_cannot_hide_the_anchors() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    // 100 certificates of other keys, given as extra, past the room a pool has for them.
    let crowd: Vec<Vec<u8>> = (0..100).map(|_| p256_identity().certificates[0].clone()).collect();
    let options = anchored(&id).with_certificates(crowd);
    let report = validate(&file, &options).remove(0);
    assert!(
        matches!(report.trust, SignatureTrust::Trusted { .. }),
        "{:?}",
        report.trust
    );
}

use laminapdf_sign::{VerifyOutcome, VerifyRequest};

/// How a test verifier answers, given the check's position and the check.
type Policy<'a> = &'a dyn Fn(usize, &VerifyRequest) -> VerifyOutcome;

/// What a verifier is asked, in order, under each way of answering: all valid (the browser's first
/// run), the truth, all invalid, and valid and invalid by turns.
fn asked_under_every_policy(doc: &Document, options: &ValidateOptions) -> Vec<Vec<[u8; 32]>> {
    use laminapdf_sign::SignatureVerifier;
    struct Asked<'a>(std::cell::RefCell<Vec<[u8; 32]>>, Policy<'a>);
    impl SignatureVerifier for Asked<'_> {
        fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
            let at = self.0.borrow().len();
            self.0.borrow_mut().push(request.fingerprint());
            (self.1)(at, request)
        }
    }
    let policies: [Policy<'_>; 4] = [
        &|_, _| VerifyOutcome::Valid,
        &|_, r| SoftwareVerifier.verify(r),
        &|_, _| VerifyOutcome::Invalid,
        &|at, _| {
            if at % 2 == 0 {
                VerifyOutcome::Valid
            } else {
                VerifyOutcome::Invalid
            }
        },
    ];
    policies
        .iter()
        .map(|policy| {
            let verifier = Asked(std::cell::RefCell::default(), *policy);
            validate_signatures(doc, options, &verifier).unwrap();
            verifier.0.into_inner()
        })
        .collect()
}

/// capability: F.04 core read
#[test]
fn the_checks_the_browser_is_asked_are_the_same_whatever_the_answers_on_every_signed_fixture() {
    use laminapdf_sign::{VerifyRequest, collect_checks};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/signed");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "pdf") {
            continue;
        }
        let Ok(doc) = Document::open(std::fs::read(&path).unwrap(), Default::default()) else {
            continue;
        };
        let options = ValidateOptions::new(NOW);
        let lists = asked_under_every_policy(&doc, &options);
        let listed: Vec<[u8; 32]> = collect_checks(&doc, &options)
            .unwrap()
            .iter()
            .map(VerifyRequest::fingerprint)
            .collect();
        for list in &lists {
            assert_eq!(list, &listed, "{}", path.display());
        }
        seen += 1;
    }
    assert!(seen >= 10);
}

/// The same, with hostile revocation data in the options: a forged long list ahead of a genuine
/// one, a flood of certificates and answers, and a delegated responder beside a forged one.
#[test]
fn the_checks_asked_do_not_depend_on_the_answers_with_hostile_revocation_data_either() {
    use laminapdf_sign::test_support::{LeafAt, OcspAnswer, big_crl, crl, delegated_ocsp_response, ocsp_response};
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let doc = Document::open(file, Default::default()).unwrap();
    let (certificates, flood) = fan_out_flood();
    let mut ocsp_list = vec![flood];
    ocsp_list.push(delegated_ocsp_response(
        &id,
        OcspAnswer::Good,
        "261120000000Z",
        "270101000000Z",
    ));
    ocsp_list.push(ocsp_response(
        &p256_identity(),
        OcspAnswer::Good,
        "261120000000Z",
        "270101000000Z",
    ));
    let crls = vec![
        big_crl(&id, 40_000, LeafAt::Last, false, None),
        crl(&id, &[2], "261125000000Z", "261120000000Z", "270101000000Z"),
    ];
    let options = anchored(&id)
        .with_certificates(certificates)
        .with_revocation(RevocationData::new(ocsp_list, crls));
    let lists = asked_under_every_policy(&doc, &options);
    assert!(lists[0].len() > 10);
    for list in &lists[1..] {
        assert_eq!(&lists[0], list);
    }
}

// ---- hostile inputs that would multiply the checks, and certificates for other purposes ----

use laminapdf_sign::test_support::{
    PURPOSE_ADOBE_DOCUMENT_SIGNING, PURPOSE_ANY, PURPOSE_CLIENT_AUTH, PURPOSE_DOCUMENT_SIGNING,
    PURPOSE_EMAIL_PROTECTION, PURPOSE_MICROSOFT_DOCUMENT_SIGNING, PURPOSE_OCSP_SIGNING, PURPOSE_TIME_STAMPING,
    fan_out_flood, p256_identity_with_purposes,
};
use laminapdf_sign::{RevocationData, SignatureVerifier};

/// Counts the checks that reach it.
struct Counting(std::cell::Cell<usize>);

impl SignatureVerifier for Counting {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        self.0.set(self.0.get() + 1);
        SoftwareVerifier.verify(request)
    }
}

/// 64 certificates of one key named alike, and a 72 KB OCSP response from that name with an answer
/// for each, given 32 times: the checks used to be asked once per certificate, per candidate issuer
/// and per responder (millions, minutes of work). They are asked once per distinct thing.
#[test]
fn a_flood_of_certificates_and_responses_does_not_multiply_the_checks() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let (certificates, response) = fan_out_flood();
    assert!(
        response.len() > 8_000,
        "a response with an answer for each of 64 certificates"
    );
    let options = anchored(&id)
        .with_certificates(certificates)
        .with_revocation(RevocationData::new(vec![response; 32], Vec::new()));
    let doc = Document::open(file, Default::default()).unwrap();
    let counting = Counting(std::cell::Cell::new(0));
    let started = std::time::Instant::now();
    let reports = validate_signatures(&doc, &options, &counting).unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(counting.0.get() <= 1_500, "{} checks", counting.0.get());
    assert!(reports[0].is_valid(), "the genuine signature is still judged");
}

fn judged_with(purposes: &[&[u8]], critical: bool) -> (SignatureTrust, Vec<&'static str>) {
    let id = p256_identity_with_purposes(purposes, critical);
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let report = validate(&file, &anchored(&id)).remove(0);
    (report.trust, report.warnings)
}

const NOT_FOR_DOCUMENTS: &str =
    "the signer's certificate is for other purposes than signing documents (extended key usage)";
const NOT_INTENDED: &str = "the signer's certificate is not intended for document signing (extended key usage)";

#[test]
fn a_signer_whose_certificate_is_for_other_purposes_is_not_trusted_to_sign_documents() {
    // Only timestamping or OCSP signing, critical or not: the certificate is for another job.
    for critical in [true, false] {
        for other in [
            &[PURPOSE_TIME_STAMPING][..],
            &[PURPOSE_OCSP_SIGNING][..],
            &[PURPOSE_OCSP_SIGNING, PURPOSE_TIME_STAMPING][..],
        ] {
            assert_eq!(
                judged_with(other, critical).0,
                SignatureTrust::Untrusted(NOT_FOR_DOCUMENTS)
            );
        }
    }
    // A critical extension without a purpose for documents: refused.
    assert_eq!(
        judged_with(&[PURPOSE_CLIENT_AUTH], true).0,
        SignatureTrust::Untrusted(NOT_FOR_DOCUMENTS)
    );
    // The same, not critical, is advisory (RFC 5280 §4.2.1.12): trusted, with a warning.
    let (trust, warnings) = judged_with(&[PURPOSE_CLIENT_AUTH], false);
    assert!(matches!(trust, SignatureTrust::Trusted { .. }), "{trust:?}");
    assert!(warnings.contains(&NOT_INTENDED), "{warnings:?}");
    // Purposes for documents, critical or not, alone and beside another job's: trusted, no warning.
    let allowed = [
        PURPOSE_ANY,
        PURPOSE_EMAIL_PROTECTION,
        PURPOSE_MICROSOFT_DOCUMENT_SIGNING,
        PURPOSE_ADOBE_DOCUMENT_SIGNING,
        PURPOSE_DOCUMENT_SIGNING,
    ];
    for allowed in allowed {
        for critical in [true, false] {
            for purposes in [&[allowed][..], &[PURPOSE_TIME_STAMPING, allowed][..]] {
                let (trust, warnings) = judged_with(purposes, critical);
                assert!(matches!(trust, SignatureTrust::Trusted { .. }), "{trust:?}");
                assert!(!warnings.contains(&NOT_INTENDED), "{warnings:?}");
            }
        }
    }
}

/// A certificate of another key with the signer's issuer and serial, among the anchors, is
/// listed before the signature's own: the signature's own certificate still decides.
#[test]
fn an_anchor_with_the_signers_issuer_and_serial_does_not_unseat_the_signers_own_certificate() {
    let id = p256_identity();
    let file = sign("corpus/hello.pdf", "Signature1", &id);
    let planted = p256_identity().certificates[0].clone();
    let options = ValidateOptions::new(NOW).with_anchors(vec![
        TrustAnchor::new("planted", planted),
        TrustAnchor::new("the test CA", id.certificates[1].clone()),
    ]);
    let report = validate(&file, &options).remove(0);
    assert!(report.is_valid(), "{report:?}");
    assert_eq!(
        report.trust,
        SignatureTrust::Trusted {
            source: "the test CA".into()
        }
    );
}

fn sign_into(bytes: Vec<u8>, field: &str, id: &TestIdentity) -> Vec<u8> {
    let mut doc = Document::open(bytes, Default::default()).unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(
        Origin::Local,
        [Sign::new_field(page, rect, field, SignParams::new(when())).into()],
    )
    .unwrap();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    sign_document(&mut doc, &signer).unwrap()
}

/// Signed twice, then the last `startxref` points one byte off: the reader rebuilds the file's
/// cross-reference data and has no chain to compare the first signature's trailer with. The first
/// signature still covers its own revision, and the report says the file was repaired.
#[test]
fn a_file_that_had_to_be_repaired_still_ends_its_first_revision_at_its_trailer() {
    let id = p256_identity();
    let first = sign("corpus/hello.pdf", "S1", &id);
    let mut two = sign_into(first, "S2", &id);
    let at = two.windows(9).rposition(|w| w == b"startxref").unwrap() + 10;
    let end = at + two[at..].iter().take_while(|b| b.is_ascii_digit()).count();
    let number: usize = std::str::from_utf8(&two[at..end]).unwrap().parse().unwrap();
    two.splice(at..end, format!("{:0width$}", number + 1, width = end - at).bytes());
    let reports = validate(&two, &anchored(&id));
    let first = reports.iter().find(|r| r.field_name.as_deref() == Some("S1")).unwrap();
    assert!(first.is_valid(), "{first:?}");
    assert!(
        matches!(first.coverage, SignatureCoverage::EarlierRevision { .. }),
        "{:?}",
        first.coverage
    );
    assert!(
        first.warnings.iter().any(|w| w.contains("damaged and repaired")),
        "{:?}",
        first.warnings
    );
}
