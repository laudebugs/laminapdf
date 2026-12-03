//! What changed after a signature, classified ([E10h]): the updates a certification level allows
//! are allowed, a second signature and a form fill are reported as what they are, and the report
//! lists each change.
//!
//! [E10h]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E10h-revision-diff-and-attacks.md
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{FieldValue, PdfDate, UserSpaceRect};
use laminapdf_ops::{DocMdpLevel, Document, Op, Origin, SetFieldValue, Sign, SignParams};
use laminapdf_save::Save as _;
use laminapdf_sign::test_support::{TestIdentity, p256_identity};
use laminapdf_sign::{
    ChangeClass, ChangeReason, ModificationLevel, SoftwareSigner, SoftwareVerifier, ValidateOptions, diff_revisions,
    sign_document, signature_revision, validate_signatures,
};
use laminapdf_test_fixtures::fixture;

const FORM: &str = "forms/invoice.pdf";
const NOW: i64 = 1_796_083_200;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn open(bytes: Vec<u8>) -> Document {
    Document::open(bytes, Default::default())
        .unwrap()
        .with_appearances(laminapdf_build::AnnotationAppearances)
}

fn signer(id: &TestIdentity) -> SoftwareSigner {
    SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap()
}

fn sign_new(doc: &mut Document, name: &str, params: SignParams) {
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(Origin::Local, [Sign::new_field(page, rect, name, params).into()])
        .unwrap();
}

fn certified(level: DocMdpLevel) -> Vec<u8> {
    let mut doc = open(fixture(FORM));
    sign_new(&mut doc, "Sig1", SignParams::new(when()).with_certify(level));
    sign_document(&mut doc, &signer(&p256_identity())).unwrap()
}

fn levels(bytes: &[u8]) -> Vec<(Option<String>, ModificationLevel)> {
    let doc = open(bytes.to_vec());
    validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier)
        .unwrap()
        .into_iter()
        .map(|r| (r.field_name, r.modifications))
        .collect()
}

fn fill(file: Vec<u8>, name: &str, text: &str) -> Vec<u8> {
    let mut doc = open(file);
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == name)
        .unwrap()
        .id;
    doc.apply_all(
        Origin::Local,
        [Op::from(SetFieldValue::new(field, FieldValue::Text(text.into())))],
    )
    .unwrap();
    let mut out = Vec::new();
    doc.save(&mut out, &laminapdf_save::SaveOptions::new()).unwrap();
    out
}

/// A `/P` of the certification, written as another level in the bytes (the signature breaks,
/// which the classifier does not look at): the file as a viewer that certified at `level` and
/// then filled the form would have written it, since the planner refuses to write that.
fn recertified(file: &[u8], from: u8, to: u8) -> Vec<u8> {
    let needle = format!("/TransformParams << /Type /TransformParams /P {from}");
    let at = file.windows(needle.len()).position(|w| w == needle.as_bytes()).unwrap() + needle.len() - 1;
    let mut out = file.to_vec();
    out[at] = b'0' + to;
    out
}

fn first(file: &[u8]) -> ModificationLevel {
    levels(file).remove(0).1
}

#[test]
fn a_file_nothing_follows_is_unmodified() {
    for level in [DocMdpLevel::NoChanges, DocMdpLevel::FormFill, DocMdpLevel::Annotate] {
        assert_eq!(first(&certified(level)), ModificationLevel::None, "{level:?}");
    }
}

/// capability: F.09 core read
#[test]
fn a_form_fill_the_level_allows_is_form_filling_and_one_it_forbids_is_not_allowed() {
    for level in [DocMdpLevel::FormFill, DocMdpLevel::Annotate] {
        let file = fill(certified(level), "number", "42");
        assert_eq!(first(&file), ModificationLevel::FormFill, "{level:?}");
    }
    let file = recertified(&fill(certified(DocMdpLevel::FormFill), "number", "42"), 2, 1);
    let ModificationLevel::Other(findings) = first(&file) else {
        panic!("a form fill under /P 1 is allowed");
    };
    assert!(
        findings.iter().any(|f| f.reason == ChangeReason::FormFillNotPermitted),
        "{findings:?}"
    );
}

#[test]
fn a_second_signature_is_signing_and_the_last_one_is_unmodified() {
    let id = p256_identity();
    let mut doc = open(fixture(FORM));
    sign_new(&mut doc, "First", SignParams::new(when()));
    sign_document(&mut doc, &signer(&id)).unwrap();
    sign_new(&mut doc, "Second", SignParams::new(when()));
    let file = sign_document(&mut doc, &signer(&id)).unwrap();
    let seen = levels(&file);
    assert_eq!(
        seen.iter().map(|(n, l)| (n.as_deref(), l.clone())).collect::<Vec<_>>(),
        [
            (Some("First"), ModificationLevel::FormFill),
            (Some("Second"), ModificationLevel::None)
        ]
    );
}

#[test]
fn a_signature_after_a_certification_that_forbids_it_is_not_allowed() {
    let id = p256_identity();
    for (level, allowed) in [
        (DocMdpLevel::NoChanges, false),
        (DocMdpLevel::FormFill, true),
        (DocMdpLevel::Annotate, true),
    ] {
        let mut doc = open(fixture(FORM));
        sign_new(&mut doc, "Sig1", SignParams::new(when()).with_certify(level));
        sign_document(&mut doc, &signer(&id)).unwrap();
        // The planner refuses a signature under /P 1: sign under /P 2 and patch it.
        let mut again = open(certified(DocMdpLevel::FormFill));
        sign_new(&mut again, "Second", SignParams::new(when()));
        let file = sign_document(&mut again, &signer(&id)).unwrap();
        let file = if allowed { file } else { recertified(&file, 2, 1) };
        let (_, verdict) = levels(&file).remove(0);
        match (allowed, verdict) {
            (true, ModificationLevel::FormFill) => {}
            (false, ModificationLevel::Other(findings)) => {
                assert!(findings.iter().any(|f| f.reason == ChangeReason::SignatureNotPermitted));
            }
            (_, other) => panic!("{level:?}: {other:?}"),
        }
    }
}

/// capability: F.10 core read
#[test]
fn diff_revisions_lists_each_change_with_its_class() {
    let file = fill(certified(DocMdpLevel::FormFill), "number", "42");
    let doc = open(file);
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Sig1")
        .unwrap()
        .id;
    let changes = diff_revisions(&doc, &field).unwrap();
    assert_ne!(changes.len(), 0);
    assert!(
        changes.iter().all(|c| c.class() == ChangeClass::FormFill),
        "{changes:?}"
    );
    assert!(changes.iter().any(|c| c.reason == ChangeReason::FieldValue));
    // A field with no signature has no changes to list.
    let other = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "number")
        .unwrap()
        .id;
    assert_eq!(diff_revisions(&doc, &other).unwrap_err().code(), "invalid-op");
}

#[test]
fn the_revision_a_signature_was_made_in_opens_as_a_document_of_its_own() {
    let signed = certified(DocMdpLevel::FormFill);
    let file = fill(signed.clone(), "number", "42");
    let doc = open(file);
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Sig1")
        .unwrap()
        .id;
    let then = signature_revision(&doc, &field, Default::default()).unwrap();
    let value = |d: &Document, name: &str| {
        d.form()
            .unwrap()
            .fields
            .into_iter()
            .find(|f| f.name == name)
            .map(|f| f.value)
    };
    assert_ne!(value(&doc, "number"), value(&then, "number"));
    assert_eq!(then.cos().whole_input().unwrap().len(), signed.len());
}

/// pyHanko wrote the document information with the second signature of `two-signatures.pdf`:
/// permitted (E10l, #894), so the first signature is judged by the second, a signature.
#[test]
fn a_second_signature_that_writes_the_document_information_is_a_signature() {
    let bytes = fixture("signed/two-signatures.pdf");
    assert_eq!(
        levels(&bytes),
        [
            (Some("Sig1".into()), ModificationLevel::FormFill),
            (Some("Sig2".into()), ModificationLevel::None),
        ]
    );
    let doc = open(bytes);
    let field = validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap()[0]
        .field
        .clone()
        .unwrap();
    let metadata: Vec<ChangeClass> = diff_revisions(&doc, &field)
        .unwrap()
        .iter()
        .filter(|c| c.reason == ChangeReason::MetadataChanged)
        .map(laminapdf_sign::RevisionChange::class)
        .collect();
    assert_eq!(metadata, [ChangeClass::PermittedLtv]);
}
