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

/// capability: F.04 core read
#[test]
fn the_checks_the_browser_is_asked_are_the_ones_a_native_verifier_sees_on_every_signed_fixture() {
    use laminapdf_sign::{SignatureVerifier, VerifyOutcome, VerifyRequest, collect_checks};
    struct Spy(std::cell::RefCell<Vec<[u8; 32]>>);
    impl SignatureVerifier for Spy {
        fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
            self.0.borrow_mut().push(request.fingerprint());
            SoftwareVerifier.verify(request)
        }
    }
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
        let spy = Spy(Default::default());
        validate_signatures(&doc, &options, &spy).unwrap();
        let listed: Vec<[u8; 32]> = collect_checks(&doc, &options)
            .unwrap()
            .iter()
            .map(VerifyRequest::fingerprint)
            .collect();
        assert_eq!(spy.0.into_inner(), listed, "{}", path.display());
        seen += 1;
    }
    assert!(seen >= 10);
}
