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
use laminapdf_sign::{SignError, SoftwareSigner, adopt_signature, finish_signature, prepare_signature, sign_document};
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
    adopt_signature(&mut doc, signed).unwrap();
    assert!(doc.pending_signing().is_none());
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
    assert_eq!(error.code(), "sign-key-unsupported");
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
