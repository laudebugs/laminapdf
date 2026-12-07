//! The planner's verdicts on the real `CreateField` and `DeleteField` (E9b), on the signed
//! fixtures: the same as `authoring.rs` asserts of their stand-ins (E9 plan §5, ADR 0007 §13),
//! before the op applies (`would_violate`) and at save time. A misclassified op is a security
//! bug, so each case must agree both ways.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{FieldKind, UserSpaceRect};
use laminapdf_ops::{
    CreateField, DeleteField, Document, FieldSpec, FormatSpec, ModificationClass, Op, Origin, WidgetSpec,
};
use laminapdf_save::{ConstraintKind, DocMdpPermission, Restriction, Save, SaveOptions, SavePlanner};

fn signed(name: &str) -> Document {
    editable(&fixture(&format!("signed/{name}"))).with_appearances(AnnotationAppearances)
}

#[derive(Debug, Clone, Copy)]
enum Real {
    Create(&'static str),
    /// A text field made with a date format, in the one op.
    CreateDated(&'static str),
    Delete(&'static str),
}

fn op(doc: &Document, real: Real) -> Op {
    match real {
        Create(name) => {
            let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
            let rect = UserSpaceRect::from_corners(50.0, 40.0, 200.0, 60.0);
            CreateField::new(name, FieldSpec::text(), vec![WidgetSpec::new(page, rect)]).into()
        }
        CreateDated(name) => {
            let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
            let rect = UserSpaceRect::from_corners(50.0, 40.0, 200.0, 60.0);
            let date = FormatSpec::Date {
                pattern: "mm/dd/yyyy".into(),
            };
            CreateField::new(name, FieldSpec::text(), vec![WidgetSpec::new(page, rect)])
                .with_format(date)
                .into()
        }
        Delete(name) => {
            let id = doc.form().unwrap().field_named(name).unwrap().id.clone();
            DeleteField::new(id).into()
        }
    }
}

fn agreed(name: &str, real: Real) -> Vec<Restriction> {
    let doc = signed(name);
    let before = SavePlanner::new(&doc).unwrap().would_violate(&op(&doc, real));
    let mut applied = signed(name);
    let made = op(&applied, real);
    applied.apply_all(Origin::Local, [made]).unwrap();
    let after = SavePlanner::new(&applied).unwrap().constraint().violations.clone();
    assert_eq!(before, after, "{name} {real:?}: would_violate and the save disagree");
    after.iter().map(|v| v.restriction).collect()
}

fn check(name: &str, cases: &[(Real, Vec<Restriction>)]) {
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|(real, expected)| {
            let got = agreed(name, *real);
            (&got != expected).then(|| format!("{real:?}: got {got:?}, expected {expected:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
}

use Real::{Create, CreateDated, Delete};
use Restriction::{FieldMdp, SignedWidget, UsageRights};

#[test]
fn approval_signatures_forbid_only_changes_to_the_signed_field() {
    check(
        "approval.pdf",
        &[(Create("extra"), vec![]), (Delete("Sig1"), vec![SignedWidget])],
    );
}

#[test]
fn an_include_lock_holds_the_fields_it_lists_on_a_paged_form() {
    check(
        "locked-page1.pdf",
        &[(Delete("Name"), vec![FieldMdp]), (Create("Other"), vec![])],
    );
}

#[test]
fn docmdp_forbids_every_field_creation_and_deletion() {
    let p1 = Restriction::DocMdp(DocMdpPermission::NoChanges);
    check(
        "certified-p1.pdf",
        &[(Create("extra"), vec![p1]), (Delete("Sig1"), vec![p1, SignedWidget])],
    );
    for (name, permission) in [
        ("certified-p2.pdf", DocMdpPermission::FormFill),
        ("certified-p3.pdf", DocMdpPermission::Annotate),
    ] {
        let p = Restriction::DocMdp(permission);
        check(
            name,
            &[(Create("extra"), vec![p]), (Delete("Sig1"), vec![p, SignedWidget])],
        );
    }
    let p2 = Restriction::DocMdp(DocMdpPermission::FormFill);
    check(
        "form-certified-p2.pdf",
        &[(Create("extra"), vec![p2]), (Delete("address"), vec![p2])],
    );
}

#[test]
fn a_lock_on_all_fields_covers_a_field_created_after_signing() {
    check(
        "locked.pdf",
        &[
            (Create("extra"), vec![FieldMdp]),
            (Delete("Sig1"), vec![SignedWidget, FieldMdp]),
        ],
    );
}

#[test]
fn an_include_lock_covers_its_fields_by_their_names() {
    check(
        "form-locked-include.pdf",
        &[
            (Create("extra"), vec![]),
            (Delete("name"), vec![FieldMdp]),
            (Delete("address"), vec![]),
        ],
    );
}

#[test]
fn an_exclude_lock_covers_every_field_it_does_not_name_new_ones_included() {
    check(
        "form-locked-exclude.pdf",
        &[
            (Create("extra"), vec![FieldMdp]),
            (Delete("name"), vec![]),
            (Delete("address"), vec![FieldMdp]),
        ],
    );
}

#[test]
fn usage_rights_without_form_rights_forbid_both() {
    check("usage-rights.pdf", &[(Create("extra"), vec![UsageRights])]);
}

#[test]
fn form_add_rights_allow_only_creating_fields() {
    check(
        "usage-rights-form-add.pdf",
        &[(Create("extra"), vec![]), (Delete("Name"), vec![UsageRights])],
    );
}

/// `/Form /Add` covers a new field, not the scripts a format writes: a field made with one is
/// refused as `SetFieldBehaviour` after the creation would be.
#[test]
fn form_add_rights_do_not_cover_a_new_field_with_a_format() {
    check("usage-rights-form-add.pdf", &[(CreateDated("when"), vec![UsageRights])]);
}

#[test]
fn form_delete_rights_allow_only_deleting_fields() {
    check(
        "usage-rights-form-delete.pdf",
        &[(Create("extra"), vec![UsageRights]), (Delete("Name"), vec![])],
    );
}

#[test]
fn both_ops_report_class_document_and_the_violation_names_the_field() {
    let mut doc = signed("form-locked-include.pdf");
    let delete = op(&doc, Delete("name"));
    let create = op(&doc, Create("extra"));
    let classes = (
        delete.class(),
        create.class(),
        delete.requires_rewrite(),
        create.requires_rewrite(),
    );
    doc.apply_all(Origin::Local, [delete]).unwrap();
    let constraint = SavePlanner::new(&doc).unwrap().constraint().clone();
    assert_eq!(
        (classes, constraint.kind(), constraint.violations.len()),
        (
            (ModificationClass::Document, ModificationClass::Document, false, false),
            ConstraintKind::Conflict,
            1
        )
    );
}

#[test]
fn a_field_created_outside_every_lock_saves_incrementally_and_keeps_the_signature() {
    let mut doc = signed("form-locked-include.pdf");
    let made = op(&doc, Create("extra"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let mut out = Vec::new();
    let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
    let original = fixture("signed/form-locked-include.pdf");
    assert_eq!((report.invalidated().len(), out.starts_with(&original)), (0, true));
}

#[test]
fn deleting_a_signed_signature_field_is_refused_without_the_override_and_saved_with_it() {
    let mut doc = signed("approval.pdf");
    let made = op(&doc, Delete("Sig1"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let refused = doc.save(&mut Vec::new(), &SaveOptions::new()).map_err(|e| e.code());
    let mut out = Vec::new();
    let report = doc
        .save(&mut out, &SaveOptions::new().with_invalidate_signatures(true))
        .unwrap();
    let reopened = editable(&out);
    assert_eq!(
        (
            refused,
            report.invalidated().len(),
            reopened.form().unwrap().fields.len()
        ),
        (Err("would-invalidate-signatures"), 1, 0)
    );
}

#[test]
fn creating_then_deleting_a_field_in_one_session_plans_and_saves() {
    let mut doc = signed("approval.pdf");
    let made = op(&doc, Create("extra"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let id = doc.form().unwrap().field_named("extra").unwrap().id.clone();
    doc.apply_all(Origin::Local, [DeleteField::new(id).into()]).unwrap();
    let constraint = SavePlanner::new(&doc).unwrap().constraint().clone();
    let saved = doc.save(&mut Vec::new(), &SaveOptions::new());
    assert_eq!(
        (constraint.signatures.len(), constraint.violations.len(), saved.is_ok()),
        (1, 0, true)
    );
}

#[test]
fn deleting_a_signed_field_of_an_encrypted_file_is_judged_with_the_reopened_base() {
    let mut doc = signed("signed-encrypted.pdf");
    let name = doc
        .form()
        .unwrap()
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Signature)
        .map(|f| f.name.clone());
    let name = name.expect("the fixture has a signature field");
    let made = op(&doc, Delete(Box::leak(name.into_boxed_str())));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let constraint = SavePlanner::new(&doc).unwrap().constraint().clone();
    let restrictions: Vec<_> = constraint.violations.iter().map(|v| v.restriction).collect();
    assert!(restrictions.contains(&SignedWidget), "{restrictions:?}");
}

#[test]
fn deleting_a_field_of_a_password_file_opens_the_base_again_with_the_password() {
    let bytes = fixture("forms/encrypted-form.pdf");
    let password = String::from_utf8(fixture("forms/encrypted-form.password")).unwrap();
    let options = laminapdf_cos::OpenOptions::default().with_password(password.trim());
    let mut doc = Document::open(bytes, options)
        .unwrap()
        .with_appearances(AnnotationAppearances);
    let id = doc.form().unwrap().field_named("address").unwrap().id.clone();
    doc.apply_all(Origin::Local, [DeleteField::new(id).into()]).unwrap();
    let planner = SavePlanner::new(&doc).unwrap();
    // The save keeps the base's protection, so only dropping it needs the rewrite.
    let kept = planner.plan(&SaveOptions::new()).unwrap();
    assert!(
        !kept
            .constraint()
            .rewrite_reasons
            .contains(&laminapdf_save::RewriteReason::EncryptedBase)
    );
    let dropped = planner.plan(&SaveOptions::new().with_remove_encryption(true)).unwrap();
    assert!(
        dropped
            .constraint()
            .rewrite_reasons
            .contains(&laminapdf_save::RewriteReason::EncryptedBase)
    );
}

#[test]
fn pruning_leaves_a_signed_fields_lock_alone_and_the_planner_judges_the_deletion_by_it() {
    let bytes = fixture("forms/reference-lists.pdf");
    let mut doc = editable(&bytes).with_appearances(AnnotationAppearances);
    let id = doc.form().unwrap().field_named("c").unwrap().id.clone();
    let before = SavePlanner::new(&doc)
        .unwrap()
        .would_violate(&DeleteField::new(id.clone()).into());
    doc.apply_all(Origin::Local, [DeleteField::new(id).into()]).unwrap();
    let after = SavePlanner::new(&doc).unwrap().constraint().violations.clone();
    let signed_lock_kept = doc.overlay().get(19).is_none();
    let restrictions = |v: &[laminapdf_save::Violation]| v.iter().map(|v| v.restriction).collect::<Vec<_>>();
    assert_eq!(
        (restrictions(&before), restrictions(&after), signed_lock_kept),
        (restrictions(&after), restrictions(&before), true)
    );
}
