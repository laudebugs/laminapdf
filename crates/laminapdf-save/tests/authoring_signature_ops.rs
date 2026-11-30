//! The planner's verdicts on a new signature field (E9f, E9 plan §2.2 and §5, ADR 0007 §13) and
//! on `UpdateFieldDef`'s lock and seed values, on the signed fixtures, before the op applies
//! (`would_violate`) and at save time. A misclassified op is a security bug, so each case must
//! agree both ways.
//!
//! A new invisible signature field at the root of the form is class `Signature`: certification at
//! P2 and P3 allows it, P1 doesn't, a UR3 signature holds it to `/Form /Add` besides
//! `/Signature /Modify`, and the field locks hold its name. A visible one, or one under a parent
//! (a name with a period), is class `Document`: pyHanko refuses a visible one after a
//! certification (E9 plan §10). An unsigned signature field is an ordinary field, whatever its
//! own `/Lock` says.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::UserSpaceRect;
use laminapdf_ops::{
    CreateField, Document, FieldSpec, LockSpec, ModificationClass, Op, Origin, SeedValue, UpdateFieldDef, WidgetSpec,
};
use laminapdf_save::{ConstraintKind, DocMdpPermission, Restriction, Save, SaveMode, SaveOptions, SavePlanner};

fn signed(name: &str) -> Document {
    editable(&fixture(&format!("signed/{name}"))).with_appearances(AnnotationAppearances)
}

#[derive(Debug, Clone, Copy)]
enum Real {
    /// A visible signature field of that name.
    Visible(&'static str),
    /// An invisible one.
    Invisible(&'static str),
    /// A text field, for comparison.
    Text(&'static str),
    /// `UpdateFieldDef` giving the field a lock and seed values.
    Lock(&'static str),
    /// A visible signature field whose `/Lock` has a `/P` (PDF 2.0), which limits an approval
    /// signature and is no certification.
    VisibleLockP(&'static str),
    /// An invisible one, with the same lock.
    InvisibleLockP(&'static str),
    /// `UpdateFieldDef` giving the field a lock with a `/P`.
    LockP(&'static str),
}

use Real::{Invisible, InvisibleLockP, Lock, LockP, Text, Visible, VisibleLockP};

fn op(doc: &Document, real: Real) -> Op {
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let rect = UserSpaceRect::from_corners(50.0, 40.0, 200.0, 80.0);
    let none = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    match real {
        Visible(name) => CreateField::new(name, FieldSpec::signature(), vec![WidgetSpec::new(page, rect)]).into(),
        Invisible(name) => CreateField::new(name, FieldSpec::signature(), vec![WidgetSpec::new(page, none)]).into(),
        Text(name) => CreateField::new(name, FieldSpec::text(), vec![WidgetSpec::new(page, rect)]).into(),
        Lock(name) => {
            let id = doc.form().unwrap().field_named(name).unwrap().id.clone();
            UpdateFieldDef::new(id)
                .with_lock(Some(LockSpec::include(["a"])))
                .with_seed(Some(SeedValue::new().with_reasons(["r"])))
                .into()
        }
        VisibleLockP(name) | InvisibleLockP(name) => {
            let spec = FieldSpec::Signature {
                lock: Some(LockSpec::include(["a"]).certifying(2)),
                seed: None,
            };
            let at = if matches!(real, Visible(_) | VisibleLockP(_)) {
                rect
            } else {
                none
            };
            CreateField::new(name, spec, vec![WidgetSpec::new(page, at)]).into()
        }
        LockP(name) => {
            let id = doc.form().unwrap().field_named(name).unwrap().id.clone();
            UpdateFieldDef::new(id)
                .with_lock(Some(LockSpec::include(["a"]).certifying(2)))
                .into()
        }
    }
}

fn agreed(name: &str, real: Real) -> Vec<Restriction> {
    let doc = signed(name);
    let made = op(&doc, real);
    // A name with a period goes under a parent, so it is no class `Signature` case.
    let class = if matches!(real, Invisible(name) | InvisibleLockP(name) if !name.contains('.')) {
        ModificationClass::Signature
    } else {
        ModificationClass::Document
    };
    assert_eq!((made.class(), made.requires_rewrite()), (class, false), "{real:?}");
    let before = SavePlanner::new(&doc).unwrap().would_violate(&made);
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

use Restriction::{DocMdp, FieldMdp, SignedWidget, UsageRights};

#[test]
fn an_approval_signature_allows_a_new_signature_field_and_holds_only_the_signed_one() {
    check(
        "approval.pdf",
        &[
            (Visible("extra"), vec![]),
            (Invisible("extra"), vec![]),
            (Lock("Sig1"), vec![SignedWidget]),
        ],
    );
}

#[test]
fn certification_at_p2_and_p3_allows_a_new_invisible_signature_field_and_p1_does_not() {
    for (name, permission) in [
        ("certified-p2.pdf", DocMdpPermission::FormFill),
        ("certified-p3.pdf", DocMdpPermission::Annotate),
    ] {
        check(
            name,
            &[
                (Invisible("extra"), vec![]),
                // A visible signature field and any other field are changes the certification
                // doesn't allow.
                (Visible("extra"), vec![DocMdp(permission)]),
                (Text("extra"), vec![DocMdp(permission)]),
            ],
        );
    }
    let p1 = DocMdp(DocMdpPermission::NoChanges);
    check(
        "certified-p1.pdf",
        &[
            (Visible("extra"), vec![p1]),
            (Invisible("extra"), vec![p1]),
            (Text("extra"), vec![p1]),
        ],
    );
    check(
        "form-certified-p2.pdf",
        &[
            (Invisible("extra"), vec![]),
            (Visible("extra"), vec![DocMdp(DocMdpPermission::FormFill)]),
            (Text("extra"), vec![DocMdp(DocMdpPermission::FormFill)]),
        ],
    );
}

/// A lock's `/P` limits an approval signature and is no certification, so a field that carries
/// one is created or updated in a signed file like any other signature field.
#[test]
fn a_lock_permission_is_no_certification_and_is_allowed_in_a_signed_file() {
    check(
        "approval.pdf",
        &[(VisibleLockP("extra"), vec![]), (InvisibleLockP("extra"), vec![])],
    );
    let p2 = DocMdp(DocMdpPermission::FormFill);
    check(
        "certified-p2.pdf",
        &[(InvisibleLockP("extra"), vec![]), (VisibleLockP("extra"), vec![p2])],
    );
    check("form-locked-include.pdf", &[(LockP("signature"), vec![])]);
    check("form-certified-p2.pdf", &[(LockP("signature"), vec![p2])]);
}

#[test]
fn a_nested_name_is_a_new_field_under_a_parent_not_a_new_signature_field() {
    // The parent's `/Kids` would change: only a field at the root of the form is the new
    // signature field a certification allows.
    let p2 = DocMdp(DocMdpPermission::FormFill);
    check(
        "certified-p2.pdf",
        &[
            (Invisible("extra"), vec![]),
            (Invisible("grp.sig"), vec![p2]),
            (Visible("grp.sig"), vec![p2]),
        ],
    );
    check(
        "form-certified-p2.pdf",
        &[(Invisible("person.sig"), vec![p2]), (Invisible("sig_root"), vec![])],
    );
    check("approval.pdf", &[(Invisible("grp.sig"), vec![])]);
}

#[test]
fn changing_a_lock_or_seed_values_is_held_like_any_change_to_the_field() {
    let sig = |p| vec![DocMdp(p), SignedWidget];
    check("approval.pdf", &[(Lock("Sig1"), vec![SignedWidget])]);
    check("certified-p1.pdf", &[(Lock("Sig1"), sig(DocMdpPermission::NoChanges))]);
    check("certified-p2.pdf", &[(Lock("Sig1"), sig(DocMdpPermission::FormFill))]);
    check("certified-p3.pdf", &[(Lock("Sig1"), sig(DocMdpPermission::Annotate))]);
    check("locked.pdf", &[(Lock("Sig1"), vec![SignedWidget, FieldMdp])]);
    check(
        "form-locked-include.pdf",
        &[(Lock("signature"), vec![]), (Lock("Sig1"), vec![SignedWidget])],
    );
    check(
        "form-certified-p2.pdf",
        &[(Lock("signature"), vec![DocMdp(DocMdpPermission::FormFill)])],
    );
}

#[test]
fn a_ur3_signature_gives_no_right_to_change_a_lock() {
    // The usage-rights files hold no signature field to apply the op to, so only the verdict
    // before the op is asserted, for a field the file doesn't have.
    for name in [
        "usage-rights.pdf",
        "usage-rights-form-add.pdf",
        "usage-rights-form-delete.pdf",
    ] {
        let doc = signed(name);
        let op: Op = UpdateFieldDef::new("f99.0".parse().unwrap())
            .with_lock(Some(LockSpec::all()))
            .into();
        let verdict: Vec<_> = SavePlanner::new(&doc)
            .unwrap()
            .would_violate(&op)
            .iter()
            .map(|v| v.restriction)
            .collect();
        assert_eq!(verdict, vec![UsageRights], "{name}");
    }
}

#[test]
fn a_field_lock_holds_the_name_of_a_new_signature_field_as_it_holds_any_new_field() {
    check(
        "locked.pdf",
        &[(Visible("extra"), vec![FieldMdp]), (Invisible("extra"), vec![FieldMdp])],
    );
    check(
        "form-locked-include.pdf",
        &[
            (Visible("extra"), vec![]),
            // `agree` is listed, and a field with it as a run of whole components counts.
            (Invisible("grp.agree"), vec![FieldMdp]),
        ],
    );
    check(
        "form-locked-exclude.pdf",
        &[(Visible("extra"), vec![FieldMdp]), (Invisible("extra"), vec![FieldMdp])],
    );
}

#[test]
fn a_ur3_signature_holds_a_new_signature_field_to_form_add() {
    // `usage-rights.pdf` grants neither /Form /Add nor /Signature /Modify; the two others grant
    // /Signature /Modify, and one of them /Form /Add. A violation is reported once.
    check(
        "usage-rights.pdf",
        &[
            (Visible("extra"), vec![UsageRights]),
            (Invisible("extra"), vec![UsageRights]),
        ],
    );
    check(
        "usage-rights-form-add.pdf",
        &[(Visible("extra"), vec![]), (Invisible("extra"), vec![])],
    );
    check(
        "usage-rights-form-delete.pdf",
        &[
            (Visible("extra"), vec![UsageRights]),
            (Invisible("extra"), vec![UsageRights]),
        ],
    );
}

#[test]
fn an_unsigned_signature_field_with_a_lock_locks_nothing() {
    // No signature is in the file: the field's own /Lock binds nothing until E10 signs it, and
    // everything is allowed, the locked fields and the field itself too.
    let doc = signed("signature-field-locked.pdf");
    let planner = SavePlanner::new(&doc).unwrap();
    assert_eq!(planner.constraint().kind(), ConstraintKind::Free);
    check(
        "signature-field-locked.pdf",
        &[
            (Lock("Sig1"), vec![]),
            (Visible("extra"), vec![]),
            (Text("name2"), vec![]),
        ],
    );
}

#[test]
fn a_new_signature_field_saves_after_the_signed_bytes_without_invalidating_anything() {
    for (file, real) in [
        ("approval.pdf", Visible("extra")),
        ("certified-p2.pdf", Invisible("extra")),
    ] {
        let mut doc = signed(file);
        let made = op(&doc, real);
        doc.apply_all(Origin::Local, [made]).unwrap();
        let mut out = Vec::new();
        let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
        assert_eq!(
            (
                report.mode(),
                report.invalidated().len(),
                out.starts_with(&fixture(&format!("signed/{file}")))
            ),
            (SaveMode::Incremental, 0, true),
            "{file}"
        );
    }
}

#[test]
fn a_new_signature_field_that_a_certification_forbids_is_refused_without_the_override() {
    let mut doc = signed("certified-p1.pdf");
    let made = op(&doc, Visible("extra"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let refused = doc.save(&mut Vec::new(), &SaveOptions::new()).map_err(|e| e.code());
    assert_eq!(refused, Err("would-invalidate-signatures"));
}
