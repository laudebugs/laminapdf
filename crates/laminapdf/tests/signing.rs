//! `Sign` in the façade ([E10d]): the planner's verdict on the signed fixtures, the op's barrier
//! and undo behaviour, and signing through `Document::prepare_signature` and `finish_signature`.
//!
//! [E10d]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E10d-pades-signing-core.md
#![cfg(all(feature = "software-signer", feature = "page-checks"))]
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

use std::collections::BTreeSet;

use laminapdf::{
    DocMdpPermission, Document, ModificationClass, Op, OpenOptions, PdfDate, Restriction, SaveOptions, Sign,
    SignParams, SoftwareSigner, UserSpaceRect,
};
use laminapdf_sign::test_support::p256_identity;
use laminapdf_test_fixtures::fixture;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn open(name: &str) -> Document {
    Document::open_bytes(fixture(name), OpenOptions::default()).unwrap()
}

/// A request to sign into a new field `Countersign` on the first page: invisible, or in a box.
fn sign_new(doc: &mut Document, visible: bool) -> Sign {
    let page = doc.page_info(0).unwrap().id;
    let rect = if visible {
        UserSpaceRect::from_corners(50.0, 40.0, 250.0, 90.0)
    } else {
        UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0)
    };
    Sign::new_field(page, rect, "Countersign", SignParams::new(when()))
}

fn restrictions(doc: &Document, op: Sign) -> BTreeSet<Restriction> {
    doc.would_violate(&Op::from(op))
        .unwrap()
        .iter()
        .map(|v| v.restriction)
        .collect()
}

/// The verdict on every kind of signed file ([E10 plan §5]): signing is allowed with no
/// certification, at P2 and P3, and into a file whose fields are locked; it is a violation at P1.
///
/// [E10 plan §5]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#5-saving-and-the-save-constraint
#[test]
fn would_violate_gives_each_signed_fixture_its_verdict() {
    let none = BTreeSet::new();
    for (name, want) in [
        ("signed/approval.pdf", none.clone()),
        ("signed/two-signatures.pdf", none.clone()),
        (
            "signed/certified-p1.pdf",
            BTreeSet::from([Restriction::DocMdp(DocMdpPermission::NoChanges)]),
        ),
        ("signed/certified-p2.pdf", none.clone()),
        ("signed/certified-p3.pdf", none.clone()),
        // A lock on every field covers a new one too; a list of names covers only those.
        ("signed/locked.pdf", BTreeSet::from([Restriction::FieldMdp])),
        ("signed/form-locked-include.pdf", none.clone()),
        (
            "signed/form-locked-exclude.pdf",
            BTreeSet::from([Restriction::FieldMdp]),
        ),
        ("signed/form-certified-p2.pdf", none),
    ] {
        let mut doc = open(name);
        let op = sign_new(&mut doc, false);
        assert_eq!(restrictions(&doc, op), want, "{name}");
    }
}

/// Signing into the signature field a file already has, which a lock on other fields leaves
/// alone ([E9f]'s `signature-field-locked.pdf` and the approval-locked file).
///
/// [E9f]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E9f-signature-fields.md
#[test]
fn signing_an_existing_unsigned_field_is_allowed_where_its_lock_covers_other_fields() {
    let doc = open("signed/signature-field-locked.pdf");
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.kind == laminapdf::FieldKind::Signature)
        .unwrap();
    let op = Sign::field(field.id.parse().unwrap(), SignParams::new(when()));
    assert!(restrictions(&doc, op).is_empty());
}

/// A visible new field is a change beyond signing, which P2 refuses (the rule for a new visible
/// signature field, ADR 0007 §13), as does P3.
#[test]
fn a_visible_new_field_is_refused_where_a_certification_allows_only_signing() {
    for name in ["signed/certified-p2.pdf", "signed/certified-p3.pdf"] {
        let mut doc = open(name);
        let op = sign_new(&mut doc, true);
        assert!(!restrictions(&doc, op).is_empty(), "{name}");
    }
    let mut doc = open("signed/approval.pdf");
    let op = sign_new(&mut doc, true);
    assert!(restrictions(&doc, op).is_empty());
}

#[test]
fn sign_is_a_barrier_op_of_class_signature_that_needs_no_rewrite() {
    let mut doc = open("corpus/hello.pdf");
    let op = Op::from(sign_new(&mut doc, false));
    assert_eq!(
        (op.class(), op.requires_rewrite()),
        (ModificationClass::Signature, false)
    );
}

#[test]
fn applying_sign_and_undoing_it_leaves_the_next_save_unchanged() {
    let original = fixture("corpus/hello.pdf");
    let mut doc = open("corpus/hello.pdf");
    let op = sign_new(&mut doc, false);
    doc.apply(vec![op.into()]).unwrap();
    assert!(doc.has_unsaved_changes());
    doc.undo().unwrap();
    // The field the op made goes with it, and so does the request for it.
    let copy = doc.save_copy(&SaveOptions::new()).unwrap();
    assert_eq!(copy.bytes, original);
    assert!(doc.prepare_signature(&p256_identity().certificates).is_err());
}

#[test]
fn a_signed_document_reopens_with_one_signature_and_is_signed_once_more_on_top() {
    let id = p256_identity();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    let mut doc = open("signed/approval.pdf");
    let original = fixture("signed/approval.pdf");
    let op = sign_new(&mut doc, false);
    doc.apply(vec![op.into()]).unwrap();
    let file = doc.sign(&signer).unwrap();
    assert!(file.starts_with(&original), "the first signature's bytes never move");
    let reopened = Document::open_bytes(file, OpenOptions::default()).unwrap();
    let fields = reopened.form().unwrap().fields;
    assert_eq!(fields.iter().filter(|f| f.signed).count(), 2);
    // Signing is a barrier: nothing is left to undo, and the document is saved.
    assert!(!doc.has_unsaved_changes());
    assert!(doc.undo().unwrap().is_none());
}

/// Signing needs a field to sign: a name taken by a signed field is refused with its code.
#[test]
fn signing_into_a_signed_field_fails_with_sign_field_signed() {
    let mut doc = open("signed/approval.pdf");
    let field = doc.form().unwrap().fields.into_iter().find(|f| f.signed).unwrap();
    let error = doc
        .apply(vec![
            Sign::field(field.id.parse().unwrap(), SignParams::new(when())).into(),
        ])
        .unwrap_err();
    assert_eq!(error.code(), "sign-field-signed");
}

#[test]
fn a_certification_that_forbids_signing_refuses_before_anything_is_made() {
    let id = p256_identity();
    let mut doc = open("signed/certified-p1.pdf");
    let op = sign_new(&mut doc, false);
    let applied = doc.apply(vec![op.into()]);
    assert!(applied.is_ok(), "the op applies; the planner holds it at signing");
    let error = doc.prepare_signature(&id.certificates).unwrap_err();
    assert_eq!(error.code(), "would-invalidate-signatures");
}

/// Undo takes a new field's request with it and redo brings back the field, not the request:
/// signing then fails loudly, and applying the op again signs.
#[test]
fn redo_brings_back_the_field_but_not_the_request_and_signing_says_so() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = sign_new(&mut doc, false);
    doc.apply(vec![op.into()]).unwrap();
    doc.undo().unwrap();
    doc.redo().unwrap();
    assert!(doc.form().unwrap().fields.iter().any(|f| f.name == "Countersign"));
    let error = doc.prepare_signature(&id.certificates).unwrap_err();
    assert_eq!(error.code(), "invalid-op");
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Countersign")
        .unwrap();
    doc.apply(vec![
        Sign::field(field.id.parse().unwrap(), SignParams::new(when())).into(),
    ])
    .unwrap();
    assert!(doc.prepare_signature(&id.certificates).is_ok());
}

/// An edit between the two calls is refused with `sign-document-changed`, and the document keeps
/// its edit and its request.
#[test]
fn an_edit_between_prepare_and_finish_is_refused_in_the_facade_too() {
    let id = p256_identity();
    let mut doc = open("corpus/hello.pdf");
    let op = sign_new(&mut doc, false);
    doc.apply(vec![op.into()]).unwrap();
    let prepared = doc.prepare_signature(&id.certificates).unwrap();
    let value = laminapdf::Signer::sign(
        &SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap(),
        prepared.to_be_signed(),
        prepared.digest_algorithm(),
    )
    .unwrap();
    let edit = laminapdf::SetMetadata::new(laminapdf::MetadataPatch::new().title(Some("Late")), None);
    doc.apply(vec![edit.into()]).unwrap();
    let error = doc.finish_signature(prepared, &value).unwrap_err();
    assert_eq!(error.code(), "sign-document-changed");
    assert!(doc.has_unsaved_changes());
    assert!(
        doc.sign(&SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates).unwrap())
            .is_ok()
    );
}

/// Every verdict a certification asks of the planner ([E10f]): `Sign { certify }` is a violation
/// on every signed fixture (a certification must be the first signature, ISO 32000-2 §12.8.2.2)
/// and allowed on a file with none, at each level; asking for a lock too changes nothing.
///
/// [E10f]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E10f-certification-and-locking.md
#[test]
fn certifying_is_a_violation_exactly_where_a_signature_exists() {
    use laminapdf::{DocMdpLevel, LockSpec};
    for (name, signed) in [
        ("corpus/hello.pdf", false),
        ("forms/invoice.pdf", false),
        ("signed/approval.pdf", true),
        ("signed/two-signatures.pdf", true),
        ("signed/certified-p1.pdf", true),
        ("signed/certified-p2.pdf", true),
        ("signed/certified-p3.pdf", true),
        ("signed/locked.pdf", true),
        ("signed/form-locked-include.pdf", true),
        ("signed/form-certified-p2.pdf", true),
        ("signed/usage-rights.pdf", true),
        ("signed/timestamp.pdf", true),
    ] {
        for level in DocMdpLevel::ALL {
            let mut doc = open(name);
            let mut op = sign_new(&mut doc, false);
            op.params = op.params.with_certify(level);
            let certify = Op::from(op.clone());
            assert_eq!(certify.class(), ModificationClass::Signature);
            let found: Vec<_> = doc
                .would_violate(&certify)
                .unwrap()
                .into_iter()
                .filter(|v| v.restriction == Restriction::CertifyNotFirst)
                .collect();
            let signatures = doc.plan(&SaveOptions::new()).unwrap().signatures;
            assert_eq!(found.is_empty(), !signed, "{name} {level:?}");
            // One violation for each signature the file holds.
            if signed {
                assert_eq!(found.len(), signatures.len(), "{name} {level:?}");
            }
            // A lock adds nothing to the verdict of a certification.
            let locked = Op::from(op.clone().with_lock_for_test(LockSpec::all().certifying(level.p())));
            assert_eq!(
                doc.would_violate(&locked).unwrap().len(),
                doc.would_violate(&certify).unwrap().len(),
                "{name} {level:?}"
            );
        }
    }
}

trait WithLock {
    fn with_lock_for_test(self, lock: laminapdf::LockSpec) -> Self;
}

impl WithLock for Sign {
    fn with_lock_for_test(mut self, lock: laminapdf::LockSpec) -> Self {
        self.params = self.params.with_lock(lock);
        self
    }
}

/// What a certification at each level lets through, op by op: the table of ISO 32000-2
/// §12.8.2.2 (Table 257) read off the planner on files certified at P1, P2 and P3. Written out
/// per class. Form filling is in the
/// round-trip suite, on files this crate certified.
#[test]
fn each_op_class_meets_the_verdict_each_certification_level_gives_it() {
    use laminapdf_ops::ModificationClass as C;
    let expected = |level: u8, class: C| match class {
        C::Signature | C::FormFill => level >= 2,
        C::Annotation => level == 3,
        // Nothing else: not the metadata, the pages, the content, nor the document's structure.
        _ => false,
    };
    let sample = |name: &str| -> Op { serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap() };
    for (level, file) in [
        (1, "signed/certified-p1.pdf"),
        (2, "signed/certified-p2.pdf"),
        (3, "signed/certified-p3.pdf"),
    ] {
        let mut doc = open(file);
        let signing = Op::from(sign_new(&mut doc, false));
        let ops = [
            (C::Metadata, sample("set-metadata")),
            (C::PageStructure, sample("rotate-page")),
            (C::Annotation, sample("add-annot-note")),
            (C::Content, sample("add-text")),
            (C::Document, sample("set-initial-view")),
            (C::Signature, signing),
        ];
        for (class, op) in ops {
            assert_eq!(op.class(), class);
            let allowed = doc.would_violate(&op).unwrap().is_empty();
            assert_eq!(allowed, expected(level, class), "{file}: {class:?}");
        }
        // A level that forbids an op names that level.
        let metadata = doc.would_violate(&sample("set-metadata")).unwrap();
        let by_level: BTreeSet<_> = metadata.iter().map(|v| v.restriction).collect();
        assert_eq!(
            by_level,
            BTreeSet::from([Restriction::DocMdp(DocMdpPermission::from_p(level.into()).unwrap())])
        );
    }
}
