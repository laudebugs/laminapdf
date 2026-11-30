//! Certification and field locks on `Sign` ([E10f]): what the signing revision holds, what the
//! planner reads back from it, and the refusals.
//!
//! With `LAMINA_SIGNED_OUT=<dir>`, every signed file is also written there for
//! `fixtures/signed/check_signed.py`, which asks pyHanko whether a later change is allowed.
//!
//! [E10f]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E10f-certification-and-locking.md
#![expect(
    clippy::unwrap_used,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{
    CreateField, DocMdpLevel, Document, FieldSpec, LockSpec, Op, Origin, SetFieldValue, Sign, SignParams, WidgetSpec,
};
use laminapdf_save::{DocMdpPermission, Restriction, SavePlanner};
use laminapdf_sign::test_support::{TestIdentity, p256_identity};
use laminapdf_sign::{SoftwareSigner, sign_document};
use laminapdf_test_fixtures::fixture;

const FORM: &str = "forms/invoice.pdf";

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn open(name: &str) -> Document {
    Document::open(fixture(name), Default::default()).unwrap()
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

fn sign_into_new(doc: &mut Document, name: &str, params: SignParams) -> laminapdf_ops::Result<()> {
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(Origin::Local, [Sign::new_field(page, rect, name, params).into()])
        .map(|_| ())
}

/// Signs `name` with `params` into a new invisible field and returns the signed file.
fn signed(name: &str, field: &str, params: SignParams) -> Vec<u8> {
    let mut doc = open(name);
    sign_into_new(&mut doc, field, params).unwrap();
    sign_document(&mut doc, &signer(&p256_identity())).unwrap()
}

fn planner_of(file: Vec<u8>) -> SavePlanner {
    SavePlanner::new(&Document::open(file, Default::default()).unwrap()).unwrap()
}

fn mentions(file: &[u8], needle: &str) -> bool {
    file.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// Each level is written as the `/P` the standard names, in a `DocMDP` reference of the first
/// signature that the catalog's `/Perms` names, and the planner reads the permission back.
#[test]
fn each_certification_level_is_read_back_by_the_planner() {
    for (level, permission) in [
        (DocMdpLevel::NoChanges, DocMdpPermission::NoChanges),
        (DocMdpLevel::FormFill, DocMdpPermission::FormFill),
        (DocMdpLevel::Annotate, DocMdpPermission::Annotate),
    ] {
        let file = signed(FORM, "Certify", SignParams::new(when()).with_certify(level));
        keep(&format!("invoice-certified-p{}.pdf", level.p()), &file);
        assert!(mentions(&file, "/TransformMethod /DocMDP"), "{level:?}");
        assert!(mentions(&file, &format!("/P {}", level.p())), "{level:?}");
        let planner = planner_of(file);
        let doc_mdp = planner.constraint().doc_mdp.as_ref().unwrap();
        assert_eq!((doc_mdp.permission, doc_mdp.assumed), (permission, false), "{level:?}");
        assert_eq!(planner.constraint().signatures.len(), 1);
    }
}

/// A certification is the first signature: any file that holds one, of any kind, refuses it
/// when the op is applied, with nothing pending.
#[test]
fn certifying_a_signed_file_fails_with_sign_certify_not_first() {
    for name in [
        "signed/approval.pdf",
        "signed/two-signatures.pdf",
        "signed/certified-p1.pdf",
        "signed/certified-p2.pdf",
        "signed/certified-p3.pdf",
        "signed/usage-rights.pdf",
        "signed/timestamp.pdf",
        "signed/locked.pdf",
        "signed/form-locked-include.pdf",
    ] {
        let mut doc = open(name);
        let params = SignParams::new(when()).with_certify(DocMdpLevel::FormFill);
        let error = sign_into_new(&mut doc, "Certify", params).unwrap_err();
        assert_eq!(error.code(), "sign-certify-not-first", "{name}");
        assert!(doc.pending_signing().is_none(), "{name}");
        assert!(!doc.has_unsaved_changes(), "{name}");
    }
}

/// A lock is written as a `FieldMDP` reference with its action and field names, and a `/Lock`
/// on the field; the planner reads the lock back and holds fields to it.
#[test]
fn a_lock_binds_the_fields_it_names_once_signed() {
    let name_field =
        |doc: &Document, name: &str| doc.form().unwrap().fields.into_iter().find(|f| f.name == name).unwrap();
    for (label, lock, locked, free) in [
        (
            "include",
            LockSpec::include(["number", "date"]),
            &["number", "date"][..],
            &["item1", "qty1"][..],
        ),
        (
            "exclude",
            LockSpec::exclude(["item1"]),
            &["number", "date"][..],
            &["item1"][..],
        ),
        ("all", LockSpec::all(), &["number", "item1"][..], &[][..]),
    ] {
        let file = signed(FORM, "Lockme", SignParams::new(when()).with_lock(lock));
        keep(&format!("invoice-locked-{label}.pdf"), &file);
        assert!(mentions(&file, "/TransformMethod /FieldMDP"), "{label}");
        assert!(mentions(&file, "/Type /SigFieldLock"), "{label}");
        let doc = Document::open(file, Default::default()).unwrap();
        let planner = SavePlanner::new(&doc).unwrap();
        let verdict = |name: &str| {
            let field = name_field(&doc, name).id;
            let op = Op::from(SetFieldValue::new(field, laminapdf_model::FieldValue::Text("x".into())));
            planner
                .would_violate(&op)
                .iter()
                .map(|v| v.restriction)
                .collect::<Vec<_>>()
        };
        for name in locked {
            assert_eq!(verdict(name), [Restriction::FieldMdp], "{label}: {name}");
        }
        for name in free {
            assert!(verdict(name).is_empty(), "{label}: {name}");
        }
    }
}

/// A field that holds a `/Lock` (E9f) binds when it is signed, with no `lock` in the request.
#[test]
fn the_lock_a_field_holds_binds_when_it_is_signed() {
    let id = p256_identity();
    let mut doc = open(FORM);
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let spec = FieldSpec::Signature {
        lock: Some(LockSpec::include(["number"])),
        seed: None,
    };
    doc.apply_all(
        Origin::Local,
        [CreateField::new("Held", spec, vec![WidgetSpec::new(page, rect)]).into()],
    )
    .unwrap();
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Held")
        .unwrap();
    doc.apply_all(Origin::Local, [Sign::field(field.id, SignParams::new(when())).into()])
        .unwrap();
    let file = sign_document(&mut doc, &signer(&id)).unwrap();
    keep("invoice-field-lock-held.pdf", &file);
    assert!(mentions(&file, "/TransformMethod /FieldMDP"));
    assert_eq!(planner_of(file).constraint().doc_mdp, None);
}

/// A certification and a lock go in one signature, as two references.
#[test]
fn a_certifying_signature_can_lock_fields_too() {
    let params = SignParams::new(when())
        .with_certify(DocMdpLevel::FormFill)
        .with_lock(LockSpec::include(["number"]).certifying(2));
    let file = signed(FORM, "Certify", params);
    keep("invoice-certified-p2-locked.pdf", &file);
    assert!(mentions(&file, "/TransformMethod /DocMDP"));
    assert!(mentions(&file, "/TransformMethod /FieldMDP"));
    let planner = planner_of(file);
    assert_eq!(
        planner.constraint().doc_mdp.as_ref().map(|d| d.permission),
        Some(DocMdpPermission::FormFill)
    );
}

/// Names in a lock are text in the signature dictionary, and can't pass for its placeholders.
#[test]
fn a_hostile_field_name_in_a_lock_cannot_pass_for_the_placeholders() {
    let decoy = "/ByteRange [0 9999999999 9999999999 9999999999] /Contents <00>";
    let params = SignParams::new(when()).with_lock(LockSpec::include([decoy]));
    let file = signed(FORM, "Lockme", params);
    keep("invoice-locked-decoy.pdf", &file);
    assert!(mentions(&file, decoy));
}

#[test]
fn a_request_that_disagrees_with_itself_or_the_field_is_refused() {
    let when = when();
    // A lock whose permission isn't the certification's, or with no certification.
    for params in [
        SignParams::new(when).with_lock(LockSpec::all().certifying(2)),
        SignParams::new(when)
            .with_certify(DocMdpLevel::Annotate)
            .with_lock(LockSpec::all().certifying(2)),
        SignParams::new(when).with_lock(LockSpec::include(["a..b"])),
    ] {
        let mut doc = open(FORM);
        let error = sign_into_new(&mut doc, "Sig", params).unwrap_err();
        assert_eq!(error.code(), "invalid-op");
    }
    // A different lock than the one the field holds, and a certifying one asked without the
    // level.
    let doc = open("signed/signature-field-locked.pdf");
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Sig1")
        .unwrap();
    let id: laminapdf_model::FieldId = field.id;
    let mut doc = doc;
    let other = SignParams::new(when).with_lock(LockSpec::all());
    let error = doc
        .apply_all(Origin::Local, [Sign::field(id.clone(), other).into()])
        .unwrap_err();
    assert_eq!(error.code(), "invalid-op");
    // The same lock as the field's is fine.
    let held = LockSpec::include(["name", "agree"]);
    doc.apply_all(
        Origin::Local,
        [Sign::field(id, SignParams::new(when).with_lock(held)).into()],
    )
    .unwrap();
}

#[test]
fn certifying_signs_to_the_same_bytes_every_time() {
    let params = SignParams::new(when()).with_certify(DocMdpLevel::Annotate);
    let id = p256_identity();
    let make = || {
        let mut doc = open("corpus/hello.pdf");
        sign_into_new(&mut doc, "Certify", params.clone()).unwrap();
        sign_document(&mut doc, &signer(&id)).unwrap()
    };
    let (first, second) = (make(), make());
    assert_eq!(first, second);
    keep("certified-p3.pdf", &first);
}

/// A certification already in the file survives a later approval signature that it allows, and
/// the planner then reads it with the second signature too.
#[test]
fn an_approval_after_a_certification_keeps_the_certification() {
    let id = p256_identity();
    let mut doc = open(FORM);
    sign_into_new(
        &mut doc,
        "Certify",
        SignParams::new(when()).with_certify(DocMdpLevel::FormFill),
    )
    .unwrap();
    sign_document(&mut doc, &signer(&id)).unwrap();
    sign_into_new(&mut doc, "Approve", SignParams::new(when())).unwrap();
    let file = sign_document(&mut doc, &signer(&id)).unwrap();
    keep("invoice-certified-p2-then-approval.pdf", &file);
    let planner = planner_of(file);
    assert_eq!(planner.constraint().signatures.len(), 2);
    assert!(planner.constraint().doc_mdp.is_some());
}
