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
    CreateField, DocMdpLevel, Document, FieldSpec, LockSpec, MetadataPatch, Op, Origin, SeedValue, SetFieldValue,
    SetMetadata, Sign, SignParams, WidgetSpec,
};
use laminapdf_save::{DocMdpPermission, Restriction, Save as _, SavePlanner};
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
        assert_eq!(DocMdpPermission::from(level), permission);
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
fn a_request_that_disagrees_with_the_field_or_the_standard_is_refused() {
    let when = when();
    let mut doc = open(FORM);
    let error = sign_into_new(
        &mut doc,
        "Sig",
        SignParams::new(when).with_lock(LockSpec::include(["a..b"])),
    )
    .unwrap_err();
    assert_eq!(error.code(), "invalid-op");
    // A different lock than the one the field holds.
    let mut doc = open("signed/signature-field-locked.pdf");
    let id = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Sig1")
        .unwrap()
        .id;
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

/// A new signature field in `doc` named `name`, with `spec`.
fn create_field(doc: &mut Document, name: &str, spec: FieldSpec) -> laminapdf_model::FieldId {
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(
        Origin::Local,
        [CreateField::new(name, spec, vec![WidgetSpec::new(page, rect)]).into()],
    )
    .unwrap();
    doc.form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == name)
        .unwrap()
        .id
}

fn sign_field(doc: &mut Document, field: laminapdf_model::FieldId, params: SignParams) -> Vec<u8> {
    doc.apply_all(Origin::Local, [Sign::field(field, params).into()])
        .unwrap();
    sign_document(doc, &signer(&p256_identity())).unwrap()
}

/// A lock's `/P` (PDF 2.0) binds an approval signature too: it stays in the field's `/Lock`, no
/// certification is written, and the planner holds later changes to it.
#[test]
fn a_lock_permission_limits_an_approval_signature_and_writes_no_certification() {
    let params = SignParams::new(when()).with_lock(LockSpec::include(["number"]).certifying(2));
    let file = signed(FORM, "Approve", params);
    keep("invoice-approval-lock-p2.pdf", &file);
    assert!(mentions(&file, "/TransformMethod /FieldMDP") && !mentions(&file, "/TransformMethod /DocMDP"));
    assert!(!mentions(&file, "/DocMDP"));
    let doc = Document::open(file, Default::default()).unwrap();
    let planner = SavePlanner::new(&doc).unwrap();
    assert_eq!(planner.constraint().doc_mdp, None);
    let rotate: Op = SetMetadata::new(MetadataPatch::new().title(Some("Late")), None).into();
    let found: Vec<_> = planner.would_violate(&rotate).iter().map(|v| v.restriction).collect();
    assert_eq!(found, [Restriction::DocMdp(DocMdpPermission::FormFill)]);
}

/// The validator permits document information and XMP written after a certification, at every
/// level (E10l, #894), but lamina does not write them: the planner holds a metadata change to the
/// certification at each level.
#[test]
fn the_planner_still_refuses_to_write_metadata_under_a_certification() {
    for level in [DocMdpLevel::NoChanges, DocMdpLevel::FormFill, DocMdpLevel::Annotate] {
        let file = signed(FORM, "Certify", SignParams::new(when()).with_certify(level));
        let planner = planner_of(file);
        let title: Op = SetMetadata::new(MetadataPatch::new().title(Some("Later")), None).into();
        let found: Vec<_> = planner.would_violate(&title).iter().map(|v| v.restriction).collect();
        assert_eq!(found, [Restriction::DocMdp(DocMdpPermission::from(level))], "{level:?}");
    }
}

/// The stricter of `certify` and a lock's `/P` is the certification; seed values' `/MDP` must agree.
#[test]
fn the_stricter_of_the_requested_and_the_field_s_level_certifies() {
    // The request's lock asks for 2, the certification for 3.
    let params = SignParams::new(when())
        .with_certify(DocMdpLevel::Annotate)
        .with_lock(LockSpec::include(["number"]).certifying(2));
    let file = signed(FORM, "Certify", params);
    keep("invoice-certified-stricter.pdf", &file);
    let doc_mdp = planner_of(file).constraint().doc_mdp.clone().unwrap();
    assert_eq!(doc_mdp.permission, DocMdpPermission::FormFill);
    // The field's seed values ask for 2: the certification is written at 2.
    let mut doc = open(FORM);
    let seed = SeedValue::new().with_mdp(2);
    let field = create_field(
        &mut doc,
        "Seeded",
        FieldSpec::Signature {
            lock: None,
            seed: Some(seed),
        },
    );
    let file = sign_field(
        &mut doc,
        field,
        SignParams::new(when()).with_certify(DocMdpLevel::FormFill),
    );
    keep("invoice-seed-mdp.pdf", &file);
    let level = planner_of(file).constraint().doc_mdp.as_ref().map(|d| d.permission.p());
    assert_eq!(level, Some(2));
}

/// Seed values that ask for a certification, a level or an approval the request doesn't make are
/// refused.
#[test]
fn seed_values_decide_between_a_certification_and_an_approval() {
    for (mdp, certify, refused) in [
        (2, None, true),
        (2, Some(DocMdpLevel::FormFill), false),
        // Another level than the field asks for, either way, as pyHanko refuses it.
        (2, Some(DocMdpLevel::Annotate), true),
        (3, Some(DocMdpLevel::NoChanges), true),
        (0, Some(DocMdpLevel::FormFill), true),
        (0, None, false),
    ] {
        let mut doc = open(FORM);
        let seed = SeedValue::new().with_mdp(mdp);
        let field = create_field(
            &mut doc,
            "Seeded",
            FieldSpec::Signature {
                lock: None,
                seed: Some(seed),
            },
        );
        let mut params = SignParams::new(when());
        params.certify = certify;
        let result = doc.apply_all(Origin::Local, [Sign::field(field, params).into()]);
        assert_eq!(result.is_err(), refused, "mdp {mdp} certify {certify:?}");
        if let Err(error) = result {
            assert_eq!(error.code(), "invalid-op");
        }
    }
}

/// A field that holds a `/Lock` with `/P` signs as an approval in a file that is signed already.
#[test]
fn a_field_with_a_lock_permission_signs_after_another_signature() {
    let mut doc = open(FORM);
    let lock = LockSpec::include(["number"]).certifying(2);
    create_field(
        &mut doc,
        "Held",
        FieldSpec::Signature {
            lock: Some(lock),
            seed: None,
        },
    );
    let mut saved = Vec::new();
    doc.save(&mut saved, &laminapdf_save::SaveOptions::new()).unwrap();
    // The field is in the file before anything is signed: a signature made later is not what
    // the field was added in.
    let mut doc = Document::open(saved, Default::default()).unwrap();
    // One key for both signatures: two throwaway CAs with one name confuse validators' caches.
    let id = p256_identity();
    sign_into_new(&mut doc, "First", SignParams::new(when())).unwrap();
    sign_document(&mut doc, &signer(&id)).unwrap();
    let held = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Held")
        .unwrap()
        .id;
    let file = {
        doc.apply_all(Origin::Local, [Sign::field(held, SignParams::new(when())).into()])
            .unwrap();
        sign_document(&mut doc, &signer(&id)).unwrap()
    };
    keep("invoice-lock-p-second.pdf", &file);
    assert_eq!(planner_of(file.clone()).constraint().signatures.len(), 2);
    // The form lists `Held` first, the revisions made `First` first: validation reports the
    // revisions' order, oldest first, with each signature's own verdict.
    let reopened = Document::open(file, Default::default()).unwrap();
    let options = laminapdf_sign::ValidateOptions::new(1_796_083_200);
    let reports = laminapdf_sign::validate_signatures(&reopened, &options, &laminapdf_sign::SoftwareVerifier).unwrap();
    let seen: Vec<_> = reports
        .iter()
        .map(|r| (r.field_name.as_deref(), r.is_valid(), r.coverage))
        .collect();
    assert_eq!(
        seen,
        [
            (
                Some("First"),
                true,
                laminapdf_sign::SignatureCoverage::EarlierRevision {
                    uncovered_bytes: seen_uncovered(&reports)
                }
            ),
            (Some("Held"), true, laminapdf_sign::SignatureCoverage::WholeFile),
        ]
    );
}

/// The bytes after the first signature's revision, as its own report says.
fn seen_uncovered(reports: &[laminapdf_sign::SignatureReport]) -> u64 {
    match reports.first().map(|r| r.coverage) {
        Some(laminapdf_sign::SignatureCoverage::EarlierRevision { uncovered_bytes }) => uncovered_bytes,
        _ => 0,
    }
}

/// A `/Lock` the library can't read is never written over, and a certification doesn't replace
/// or edit a `/Perms` that isn't a dictionary.
#[test]
fn what_the_file_holds_but_the_library_cannot_read_is_not_replaced() {
    // `/Lock null`, patched over the lock's reference in a saved file.
    let mut doc = open(FORM);
    let lock = LockSpec::include(["number"]);
    create_field(
        &mut doc,
        "Held",
        FieldSpec::Signature {
            lock: Some(lock),
            seed: None,
        },
    );
    let mut bytes = Vec::new();
    doc.save(&mut bytes, &laminapdf_save::SaveOptions::new()).unwrap();
    let at = bytes.windows(6).position(|w| w == b"/Lock ").unwrap() + 6;
    let end = at + bytes[at..].iter().position(|b| *b == b'R').unwrap() + 1;
    let mut patched = bytes.clone();
    patched[at..end].copy_from_slice(&[b"null".as_slice(), &vec![b' '; end - at - 4]].concat());
    let mut doc = Document::open(patched, Default::default()).unwrap();
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Held")
        .unwrap()
        .id;
    let error = doc
        .apply_all(
            Origin::Local,
            [Sign::field(field.clone(), SignParams::new(when())).into()],
        )
        .unwrap_err();
    assert_eq!(error.code(), "invalid-op");
    let with_lock = SignParams::new(when()).with_lock(LockSpec::all());
    assert_eq!(
        doc.apply_all(Origin::Local, [Sign::field(field, with_lock).into()])
            .unwrap_err()
            .code(),
        "invalid-op"
    );
}

/// A one-page file with no cross-reference data (so it is opened repaired), whose catalog is
/// `catalog` and whose other objects are `extra`.
fn bare_pdf(catalog: &str, trailer_root: &str, extra: &str) -> Vec<u8> {
    format!(
        "%PDF-1.7\n1 0 obj\n{catalog}\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\n{extra}\
         trailer\n<< /Root {trailer_root} /Size 9 >>\n%%EOF\n"
    )
    .into_bytes()
}

fn certify_bytes(bytes: Vec<u8>, params: SignParams) -> laminapdf_sign::Result<Vec<u8>> {
    let mut doc = Document::open(bytes, Default::default()).unwrap();
    sign_into_new(&mut doc, "Certify", params).unwrap();
    sign_document(&mut doc, &signer(&p256_identity()))
}

/// A certification keeps the other `/Perms` entries and never edits a `/Perms` object other things
/// refer to.
#[test]
fn certifying_leaves_perms_it_shares_alone() {
    let params = SignParams::new(when()).with_certify(DocMdpLevel::FormFill);
    let shared = bare_pdf(
        "<< /Type /Catalog /Pages 2 0 R /Perms 4 0 R /Other 4 0 R >>",
        "1 0 R",
        "4 0 obj\n<< /Kept true >>\nendobj\n",
    );
    let file = certify_bytes(shared, params).unwrap();
    let doc = Document::open(file, Default::default()).unwrap();
    let catalog = doc.catalog().unwrap();
    let dict_of = |key: &str| {
        doc.deref(catalog.get(key).unwrap())
            .unwrap()
            .as_dict()
            .cloned()
            .unwrap()
    };
    let (perms, other) = (dict_of("Perms"), dict_of("Other"));
    assert!(perms.contains_key("DocMDP") && perms.contains_key("Kept"));
    assert!(other.contains_key("Kept") && !other.contains_key("DocMDP"));
}

/// `/Data` of a `FieldMDP` reference names the catalog, which must be an indirect object.
#[test]
fn a_lock_in_a_file_with_a_direct_catalog_is_refused() {
    let objects: [&[u8]; 3] = [
        b"<< /Type /Marker >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
    ];
    let direct = laminapdf_test_fixtures::classic(&objects, "<< /Size 4 /Root << /Type /Catalog /Pages 2 0 R >> >>");
    let params = SignParams::new(when()).with_lock(LockSpec::all());
    let error = certify_bytes(direct.clone(), params).unwrap_err();
    assert_eq!(error.code(), "invalid-op");
    // A certification alone needs no `/Data`.
    certify_bytes(direct, SignParams::new(when()).with_certify(DocMdpLevel::FormFill)).unwrap();
}

/// A signature dictionary no field and no `/Perms` entry holds, in a repaired file, is a
/// signature all the same: the planner finds it, and so does the check that a certification is
/// the first.
#[test]
fn a_signature_nothing_refers_to_still_stops_a_certification() {
    let orphan = bare_pdf(
        "<< /Type /Catalog /Pages 2 0 R >>",
        "1 0 R",
        "5 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 0 0 0] /Contents <00> >>\nendobj\n",
    );
    let mut doc = Document::open(orphan, Default::default()).unwrap();
    assert!(doc.was_repaired());
    assert_eq!(planner_of_doc(&doc).constraint().signatures.len(), 1);
    let params = SignParams::new(when()).with_certify(DocMdpLevel::FormFill);
    let error = sign_into_new(&mut doc, "Certify", params).unwrap_err();
    assert_eq!(error.code(), "sign-certify-not-first");
}

fn planner_of_doc(doc: &Document) -> SavePlanner {
    SavePlanner::new(doc).unwrap()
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
