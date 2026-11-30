//! Two-phase signing end to end: a document, a `Sign` op, a signer, and a file that verifies.
//!
//! With `LAMINA_SIGNED_OUT=<dir>`, every signed file is also written there for
//! `fixtures/signed/check_signed.py` (pyHanko and `pdfsig`).
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{DigestAlgorithm, Document, Origin, Sign, SignParams, SubFilter};
use laminapdf_sign::test_support::{TestIdentity, p256_identity, p384_identity};
use laminapdf_sign::{SignError, SoftwareSigner, finish_and_adopt, finish_signature, prepare_signature, sign_document};
use laminapdf_test_fixtures::fixture;
use p256::pkcs8::DecodePrivateKey;
use sha2::{Digest, Sha256};
use signature::hazmat::PrehashSigner;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn open(name: &str) -> Document {
    Document::open(fixture(name), Default::default()).unwrap()
}

fn invisible(doc: &Document, name: &str, params: SignParams) -> Sign {
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    Sign::new_field(page, UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0), name, params)
}

fn signer(id: &TestIdentity) -> SoftwareSigner {
    SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap()
}

/// Writes `bytes` to `LAMINA_SIGNED_OUT`, when it is set.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("LAMINA_SIGNED_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

fn sign_new(name: &str, field: &str, params: SignParams, id: &TestIdentity) -> (Document, Vec<u8>) {
    let mut doc = open(name);
    let op = invisible(&doc, field, params);
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let bytes = sign_document(&mut doc, &signer(id)).unwrap();
    (doc, bytes)
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack.windows(needle.len()).position(|w| w == needle).unwrap()
}

/// The `/ByteRange` numbers and the offsets of the `/Contents` string of the last signature.
fn layout(file: &[u8]) -> ([usize; 4], usize, usize) {
    let key = file
        .windows(b"/ByteRange [".len())
        .rposition(|w| w == b"/ByteRange [")
        .unwrap();
    let start = key + b"/ByteRange [".len();
    let end = start + file[start..].iter().position(|b| *b == b']').unwrap();
    let numbers: Vec<usize> = std::str::from_utf8(&file[start..end])
        .unwrap()
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    let contents = key + find(&file[key..], b"/Contents <") + b"/Contents ".len();
    let close = contents + file[contents..].iter().position(|b| *b == b'>').unwrap();
    ([numbers[0], numbers[1], numbers[2], numbers[3]], contents, close)
}

#[test]
fn the_byte_layout_has_no_slack_for_an_attacker() {
    let (_, file) = sign_new(
        "corpus/hello.pdf",
        "Signature1",
        SignParams::new(when()).with_reason("test"),
        &p256_identity(),
    );
    keep("b-b-invisible.pdf", &file);
    let ([a, b, c, d], open, close) = layout(&file);
    // a is zero, b is the `<`, the gap is exactly the hex string, and c + d is the file's end.
    assert_eq!((a, b), (0, open));
    assert_eq!(c, close + 1);
    assert_eq!(c + d, file.len());
    assert!(file[open + 1..close].iter().all(u8::is_ascii_hexdigit));
    // The CMS is DER: a SEQUENCE, padded with zero digits.
    assert_eq!(&file[open + 1..open + 3], b"30");
    assert!(file[..file.len() - 1].starts_with(b"%PDF"));
}

#[test]
fn the_message_digest_is_the_hash_of_the_two_ranges() {
    let (_, file) = sign_new(
        "corpus/hello.pdf",
        "Signature1",
        SignParams::new(when()),
        &p256_identity(),
    );
    let ([_, b, c, _], _, _) = layout(&file);
    let digest = Sha256::new()
        .chain_update(&file[..b])
        .chain_update(&file[c..])
        .finalize();
    // Content of the messageDigest attribute: OCTET STRING of 32 bytes after its OID.
    let hex: String = file[b + 1..c - 1].iter().map(|x| *x as char).collect();
    let der = hex_to_bytes(&hex);
    let oid = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
    let at = find(&der, &oid);
    assert!(der[at..].windows(32).any(|w| w == digest.as_slice()));
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_same_key_time_and_file_sign_to_the_same_bytes() {
    let id = p256_identity();
    let params = SignParams::new(when()).with_reason("determinism");
    let (_, first) = sign_new("corpus/hello.pdf", "Signature1", params.clone(), &id);
    let (_, second) = sign_new("corpus/hello.pdf", "Signature1", params, &id);
    assert_eq!(first, second);
}

#[test]
fn an_external_signer_in_two_phases_gives_the_one_shot_file() {
    let id = p256_identity();
    let params = SignParams::new(when());
    let (_, one_shot) = sign_new("corpus/hello.pdf", "Signature1", params.clone(), &id);

    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", params);
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    // WebCrypto answers with the raw r and s, over a hash it computes itself.
    let key = p256::ecdsa::SigningKey::from_pkcs8_der(&id.pkcs8).unwrap();
    let prehash = Sha256::digest(prepared.to_be_signed());
    let raw: p256::ecdsa::Signature = key.sign_prehash(&prehash).unwrap();
    assert_eq!(raw.to_bytes().len(), 64);
    let signed = finish_signature(prepared, &raw.to_bytes()).unwrap();
    assert_eq!(signed, one_shot);
    keep("two-phase.pdf", &signed);
    // Adopted through the document it was prepared from, which is unchanged.
    let mut again = open("corpus/hello.pdf");
    let op = invisible(&again, "Signature1", SignParams::new(when()));
    again.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut again, &id.certificates).unwrap();
    let prehash = Sha256::digest(prepared.to_be_signed());
    let raw: p256::ecdsa::Signature = key.sign_prehash(&prehash).unwrap();
    assert_eq!(
        finish_and_adopt(&mut again, prepared, &raw.to_bytes()).unwrap(),
        one_shot
    );
    assert!(again.pending_signing().is_none());
}

#[test]
fn a_placeholder_too_small_reports_what_to_reserve_and_a_retry_fits() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()).with_reserve(64));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    assert_eq!(prepared.capacity(), 64);
    let value = signer(&id).sign_for_test(&prepared);
    let Err(SignError::PlaceholderTooSmall { needed, held }) = finish_signature(prepared, &value) else {
        panic!("the CMS can't fit 64 bytes");
    };
    assert_eq!((held, needed % 1024), (64, 0));
    assert_eq!(
        SignError::PlaceholderTooSmall { needed, held }.code(),
        "sign-placeholder-too-small"
    );

    // Prepare again with the size: one more digest, not a second save.
    doc.cancel_signing().unwrap();
    let op = invisible(
        &doc,
        "Signature2",
        SignParams::new(when()).with_reserve(u32::try_from(needed).unwrap()),
    );
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let signed = sign_document(&mut doc, &signer(&id)).unwrap();
    assert!(signed.len() > needed);
    keep("after-a-retry.pdf", &signed);
}

trait SignForTest {
    fn sign_for_test(&self, prepared: &laminapdf_sign::PreparedSignature) -> Vec<u8>;
}

impl SignForTest for SoftwareSigner {
    fn sign_for_test(&self, prepared: &laminapdf_sign::PreparedSignature) -> Vec<u8> {
        laminapdf_sign::Signer::sign(self, prepared.to_be_signed(), prepared.digest_algorithm()).unwrap()
    }
}

#[test]
fn a_signature_value_of_the_wrong_shape_is_refused() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    let Err(error) = finish_signature(prepared, &[1, 2, 3]) else {
        panic!("three bytes are no signature")
    };
    assert_eq!(error.code(), "sign-signer-failed");
}

#[test]
fn a_key_that_isnt_ecdsa_or_rsa_is_unsupported() {
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    for junk in [vec![], vec![1, 2, 3], vec![0x30, 0x03, 0x02, 0x01, 0x00]] {
        let Err(error) = prepare_signature(&mut doc, &[junk]) else {
            panic!("not a certificate")
        };
        assert_eq!(error.code(), "sign-key-unsupported");
    }
    assert!(prepare_signature(&mut doc, &[]).is_err());
}

#[test]
fn nothing_pending_means_nothing_to_prepare() {
    let mut doc = open("corpus/hello.pdf");
    let Err(error) = prepare_signature(&mut doc, &p256_identity().certificates) else {
        panic!("nothing pending")
    };
    assert_eq!(error.code(), "invalid-op");
}

#[test]
fn a_signed_field_is_not_signed_again() {
    let id = p256_identity();
    let (mut doc, _) = sign_new("corpus/hello.pdf", "Signature1", SignParams::new(when()), &id);
    let field = doc
        .form()
        .unwrap()
        .fields
        .iter()
        .find(|f| f.name == "Signature1")
        .unwrap()
        .id
        .clone();
    let Err(error) = doc.apply_all(Origin::Local, [Sign::field(field, SignParams::new(when())).into()]) else {
        panic!("signed already")
    };
    assert_eq!(error.code(), "sign-field-signed");
}

#[test]
fn the_other_digests_and_curves_sign() {
    for (digest, id) in [
        (DigestAlgorithm::Sha384, p256_identity()),
        (DigestAlgorithm::Sha512, p256_identity()),
        (DigestAlgorithm::Sha256, p384_identity()),
        (DigestAlgorithm::Sha384, p384_identity()),
    ] {
        let params = SignParams::new(when()).with_digest(digest);
        let (_, file) = sign_new("corpus/hello.pdf", "Signature1", params, &id);
        keep(&format!("b-b-{digest:?}-{}.pdf", id.certificates[0].len()), &file);
        assert!(file.windows(8).any(|w| w == b"/ByteRan"));
    }
}

#[test]
fn the_adobe_sub_filter_carries_a_signing_time_and_no_certificate_attribute() {
    let params = SignParams::new(when()).with_subfilter(SubFilter::Pkcs7Detached);
    let (_, file) = sign_new("corpus/hello.pdf", "Signature1", params, &p256_identity());
    keep("pkcs7-detached.pdf", &file);
    assert!(
        file.windows(b"/SubFilter /adbe.pkcs7.detached".len())
            .any(|w| w == b"/SubFilter /adbe.pkcs7.detached")
    );
    let ([_, b, c, _], _, _) = layout(&file);
    let hex: String = file[b + 1..c - 1].iter().map(|x| *x as char).collect();
    let der = hex_to_bytes(&hex);
    let signing_time = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x05];
    let certificate_v2 = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f];
    assert!(der.windows(9).any(|w| w == signing_time));
    assert!(!der.windows(11).any(|w| w == certificate_v2));
}

#[test]
fn a_second_signature_leaves_the_first_one_covering_its_revision() {
    let id = p256_identity();
    let (mut doc, first) = sign_new("corpus/hello.pdf", "Signature1", SignParams::new(when()), &id);
    let op = invisible(&doc, "Signature2", SignParams::new(when()).with_reason("countersign"));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let second = sign_document(&mut doc, &signer(&id)).unwrap();
    keep("signed-twice.pdf", &second);
    assert!(second.starts_with(&first), "the first signature's bytes never move");
    assert_eq!(
        second
            .windows(b"/ByteRange [".len())
            .filter(|w| *w == b"/ByteRange [")
            .count(),
        2
    );
}

#[test]
fn signing_after_a_certification_follows_the_level() {
    // P1 forbids any change, P2 and P3 allow signing (ISO 32000-2 Table 257).
    for (name, allowed) in [
        ("signed/certified-p1.pdf", false),
        ("signed/certified-p2.pdf", true),
        ("signed/certified-p3.pdf", true),
    ] {
        let id = p256_identity();
        let mut doc = open(name);
        let op = invisible(&doc, "Countersign", SignParams::new(when()));
        doc.apply_all(Origin::Local, [op.into()]).unwrap();
        let result = sign_document(&mut doc, &signer(&id));
        assert_eq!(
            result.is_ok(),
            allowed,
            "{name}: {:?}",
            result.as_ref().err().map(ToString::to_string)
        );
        match result {
            Ok(file) => keep(&format!("after-{}", name.rsplit('/').next().unwrap()), &file),
            Err(error) => assert_eq!(error.code(), "would-invalidate-signatures", "{name}: {error}"),
        }
    }
}

#[test]
fn a_repaired_base_is_rewritten_then_signed_in_one_save() {
    let id = p256_identity();
    let (doc, file) = sign_new("corpus/hello-broken.pdf", "Signature1", SignParams::new(when()), &id);
    keep("rewrite-then-sign.pdf", &file);
    // The rewrite is the base of the signing revision: two end-of-file markers, the second
    // after the first, and the document reopens with the signature in it.
    assert!(file.windows(5).filter(|w| *w == b"%%EOF").count() >= 2);
    assert!(
        doc.form()
            .unwrap()
            .fields
            .iter()
            .any(|f| f.name == "Signature1" && f.signed)
    );
}

/// Text in the same revision that looks like the placeholders (a title that spells them out) is
/// not mistaken for them: the signature dictionary is the newest object, and the locator reads it.
#[test]
fn text_that_looks_like_the_placeholders_does_not_pass_for_them() {
    use laminapdf_ops::{MetadataPatch, SetMetadata};
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let decoy = "/ByteRange [0 9999999999 9999999999 9999999999] /Contents <0000000000000000>";
    doc.apply_all(
        Origin::Local,
        [SetMetadata::new(MetadataPatch::new().title(Some(decoy)), None).into()],
    )
    .unwrap();
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let file = sign_document(&mut doc, &signer(&id)).unwrap();
    keep("decoy-in-the-revision.pdf", &file);
    // The decoy is still there, untouched, and the real dictionary was filled in.
    assert!(file.windows(decoy.len()).any(|w| w == decoy.as_bytes()));
    let ([a, b, _, _], open, _) = layout(&file);
    assert_eq!((a, b), (0, open));
}

/// What the signature was prepared for is what it is finished on: an edit between the two calls,
/// another document, or none, is refused with the document untouched.
#[test]
fn a_document_edited_after_prepare_or_another_one_is_refused_and_left_alone() {
    use laminapdf_ops::{MetadataPatch, SetMetadata};
    let id = p256_identity();
    let signer = signer(&id);
    let prepare = |name: &str| {
        let mut doc = open(name);
        let op = invisible(&doc, "Signature1", SignParams::new(when()));
        doc.apply_all(Origin::Local, [op.into()]).unwrap();
        let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
        let value =
            laminapdf_sign::Signer::sign(&signer, prepared.to_be_signed(), prepared.digest_algorithm()).unwrap();
        (doc, prepared, value)
    };
    // An edit in between.
    let (mut doc, prepared, value) = prepare("corpus/hello.pdf");
    doc.apply_all(
        Origin::Local,
        [SetMetadata::new(MetadataPatch::new().title(Some("Late")), None).into()],
    )
    .unwrap();
    let error = finish_and_adopt(&mut doc, prepared, &value).unwrap_err();
    assert_eq!(error.code(), "sign-document-changed");
    // Untouched: the edit and the request are still there, and the document can sign again.
    let title = |doc: &Document| laminapdf_ops::read_metadata(doc).unwrap().title;
    assert_eq!(title(&doc).as_deref(), Some("Late"));
    assert!(doc.pending_signing().is_some() && doc.has_unsaved_changes());
    let file = sign_document(&mut doc, &signer).unwrap();
    assert!(file.windows(4).any(|w| w == b"Late"), "the edit is in the signed file");

    // Another document with a request of its own, and one with none.
    let (_, prepared, value) = prepare("corpus/hello.pdf");
    let mut other = open("forms/blank-page.pdf");
    let op = invisible(&other, "Signature1", SignParams::new(when()));
    other.apply_all(Origin::Local, [op.into()]).unwrap();
    let error = finish_and_adopt(&mut other, prepared, &value).unwrap_err();
    assert_eq!(error.code(), "sign-document-changed");
    assert!(other.pending_signing().is_some());
    let (_, prepared, value) = prepare("corpus/hello.pdf");
    let mut bare = open("corpus/hello.pdf");
    assert_eq!(
        finish_and_adopt(&mut bare, prepared, &value).unwrap_err().code(),
        "invalid-op"
    );
}

#[test]
fn a_hostile_reserve_and_a_level_that_does_not_go_with_the_sub_filter_are_refused() {
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()).with_reserve(u32::MAX));
    assert_eq!(
        doc.apply_all(Origin::Local, [op.into()]).unwrap_err().code(),
        "invalid-op"
    );
    let mut params = SignParams::new(when()).with_subfilter(SubFilter::Pkcs7Detached);
    params.level = Some(laminapdf_ops::PadesLevel::Bb);
    let op = invisible(&doc, "Signature1", params);
    assert_eq!(
        doc.apply_all(Origin::Local, [op.into()]).unwrap_err().code(),
        "invalid-op"
    );
    let op = invisible(
        &doc,
        "Signature1",
        SignParams::new(when()).with_reserve(laminapdf_ops::MAX_RESERVE),
    );
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
}

#[test]
fn a_visible_signature_is_valid_too() {
    let id = p256_identity();
    let mut doc = open("forms/blank-page.pdf").with_appearances(laminapdf_build::AnnotationAppearances);
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(100.0, 100.0, 300.0, 150.0);
    let op = Sign::new_field(page, rect, "Visible1", SignParams::new(when()).with_reason("visible"));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let file = sign_document(&mut doc, &signer(&id)).unwrap();
    keep("visible-b-b.pdf", &file);
    let reopened = laminapdf_model::Document::open(file, Default::default()).unwrap();
    let field = reopened.form().unwrap();
    assert!(
        field
            .field_named("Visible1")
            .is_some_and(|f| f.signed && !f.widgets.is_empty())
    );
}

#[test]
fn a_base_with_cross_reference_and_object_streams_signs_over_the_right_ranges() {
    let id = p256_identity();
    let mut doc = open("corpus/hello-xrefstm.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    let digest = prepared.message_digest().to_vec();
    let [a, b, c, d] = prepared.byte_range();
    let value =
        laminapdf_sign::Signer::sign(&signer(&id), prepared.to_be_signed(), prepared.digest_algorithm()).unwrap();
    let file = finish_and_adopt(&mut doc, prepared, &value).unwrap();
    keep("xref-stream-base.pdf", &file);
    // The ranges the signature states are the ones laid out, and they hash to the digest signed.
    let (numbers, open, close) = layout(&file);
    assert_eq!(numbers, [a, b, c, d]);
    assert_eq!((a, b, c, c + d), (0, open, close + 1, file.len()));
    let again = Sha256::new()
        .chain_update(&file[..b])
        .chain_update(&file[c..])
        .finalize();
    assert_eq!(again.as_slice(), digest.as_slice());
    assert!(
        file.starts_with(&fixture("corpus/hello-xrefstm.pdf")),
        "the base is untouched"
    );
}

/// A save that drops the encryption lifts the refusal: the planner wants a rewrite an encrypted
/// file can't have, so the signature waits until the file is saved without its protection.
#[test]
fn an_encrypted_document_is_refused_until_the_encryption_is_removed() {
    let id = p256_identity();
    let mut doc = open("encrypted/r4-aes-128-empty.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let error = prepare_signature(&mut doc, &id.certificates).unwrap_err();
    assert_eq!(error.code(), "encryption-no-entropy", "{error}");
    assert!(doc.pending_signing().is_some());
    let options = laminapdf_save::SaveOptions::new().with_remove_encryption(true);
    laminapdf_save::Save::save_and_rebase(&mut doc, Vec::new(), &options).unwrap();
    assert!(sign_document(&mut doc, &signer(&id)).is_ok());
}

/// A call that changes nothing between the two phases does not stop the signature; an edit does.
#[test]
fn a_no_op_between_prepare_and_finish_still_finishes() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    let value =
        laminapdf_sign::Signer::sign(&signer(&id), prepared.to_be_signed(), prepared.digest_algorithm()).unwrap();
    doc.apply_all(Origin::Local, []).unwrap();
    doc.calculate().unwrap();
    assert!(doc.begin(Origin::Local).is_ok() && doc.commit().is_ok());
    assert!(doc.commit().is_err(), "a failed commit");
    assert!(finish_and_adopt(&mut doc, prepared, &value).is_ok());
}

/// RSA has no key made here (the `rsa` crate is not a dependency yet), so what is exercised is
/// the certificate's reading and the check of the value's length against its modulus: a value
/// of another length is refused and one of the modulus's length builds, unverified.
#[test]
fn an_rsa_certificate_is_read_and_its_value_checked_by_length_only() {
    let cert = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fuzz/seeds/sign_cert/rsa-cert.der"
    ))
    .unwrap();
    assert_eq!(
        laminapdf_sign::certificate_algorithm(&cert).unwrap().name(),
        "rsaPkcs1v15"
    );
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()).with_reserve(4096));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let certificates = vec![cert];
    let prepared = prepare_signature(&mut doc, &certificates).unwrap();
    assert_eq!(prepared.algorithm().name(), "rsaPkcs1v15");
    let again = prepare_signature(&mut doc, &certificates).unwrap();
    for wrong in [vec![], vec![7; 255], vec![7; 257]] {
        let error = finish_signature(prepare_signature(&mut doc, &certificates).unwrap(), &wrong).unwrap_err();
        assert_eq!(error.code(), "sign-signer-failed", "{} bytes", wrong.len());
    }
    assert!(finish_signature(again, &[7; 256]).is_ok());
}

#[test]
fn a_prepared_signature_debug_never_dumps_the_file() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = invisible(&doc, "Signature1", SignParams::new(when()));
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let prepared = prepare_signature(&mut doc, &id.certificates).unwrap();
    let shown = format!("{prepared:?}");
    assert!(shown.len() < 200 && !shown.contains("%PDF"), "{shown}");
}

/// The names the bindings use are those of `ALL`, each once.
#[test]
fn the_algorithm_and_digest_names_are_pinned() {
    let names: Vec<&str> = laminapdf_sign::SignatureAlgorithm::ALL
        .iter()
        .map(|a| a.name())
        .collect();
    assert_eq!(names, ["ecdsaP256", "ecdsaP384", "rsaPkcs1v15"]);
    let digests: Vec<&str> = DigestAlgorithm::ALL.iter().map(|d| d.name()).collect();
    assert_eq!(digests, ["sha256", "sha384", "sha512"]);
}
