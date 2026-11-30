//! The planner's verdicts on the real `SetFieldBehaviour`, `SetCalculationOrder` and `SetTabOrder`
//! (E9g) on the signed fixtures: the rules of E9 plan §5 and ADR 0007 §13, before the op applies
//! (`would_violate`) and at save time. A misclassified op is a security bug, so each case must
//! agree both ways and give the verdict of the plan: a behaviour names its field and is held by
//! the locks that cover it; a calculation or tab order names none and keeps the class rule.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::FieldKind;
use laminapdf_ops::{
    CalculateSpec, Document, FormatSpec, FunctionSpec, ModificationClass, Op, Origin, SetCalculationOrder,
    SetFieldBehaviour, SetTabOrder, TabOrderSpec,
};
use laminapdf_save::{DocMdpPermission, Restriction, Save, SaveOptions, SavePlanner};

fn signed(name: &str) -> Document {
    editable(&fixture(&format!("signed/{name}"))).with_appearances(AnnotationAppearances)
}

#[derive(Debug, Clone, Copy)]
enum Real {
    /// `SetFieldBehaviour` giving the field named so a number format.
    Format(&'static str),
    /// `SetFieldBehaviour` giving the field named so a calculation over the other fields.
    Calculate(&'static str),
    /// `SetCalculationOrder` listing the form's calculated fields, in reverse.
    Order,
    /// `SetTabOrder` of the first page, rows.
    Tabs,
}

fn op(doc: &Document, real: Real) -> Op {
    use Real::{Calculate, Format, Order, Tabs};
    let form = doc.form().unwrap();
    let field = |name: &str| {
        form.field_named(name)
            .unwrap_or_else(|| panic!("no field {name}"))
            .clone()
    };
    match real {
        Format(name) => SetFieldBehaviour::new(field(name).id)
            .with_format(Some(FormatSpec::Percent {
                decimals: 1,
                separator: None,
                prepend: false,
            }))
            .into(),
        Calculate(name) => {
            // Over a field of the form that isn't the one changed.
            let other = form
                .fields
                .iter()
                .find(|f| f.name != name && f.kind != FieldKind::Signature);
            SetFieldBehaviour::new(field(name).id)
                .with_calculate(Some(CalculateSpec::new(
                    FunctionSpec::Sum,
                    [other.unwrap_or_else(|| panic!("no other field")).name.clone()],
                )))
                .into()
        }
        Order => {
            let mut calculated = Vec::new();
            for f in &form.fields {
                if doc.calculates(f).unwrap() {
                    calculated.push(f.id.clone());
                }
            }
            calculated.reverse();
            SetCalculationOrder::new(calculated).into()
        }
        Tabs => SetTabOrder::new(
            doc.pages().unwrap().iter().next().unwrap().id().clone(),
            TabOrderSpec::Rows,
        )
        .into(),
    }
}

fn agreed(name: &str, real: Real) -> Vec<Restriction> {
    let doc = signed(name);
    let made = op(&doc, real);
    assert_eq!(
        (made.class(), made.requires_rewrite()),
        (ModificationClass::Document, false)
    );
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

use Real::{Calculate, Format, Order, Tabs};

/// What `would_violate` says of `real` before it applies, for an op that changes nothing in this
/// file (an empty calculation order in a form with no calculation), so no save can agree.
fn judged(name: &str, real: Real) -> Vec<Restriction> {
    let doc = signed(name);
    let made = op(&doc, real);
    SavePlanner::new(&doc)
        .unwrap()
        .would_violate(&made)
        .iter()
        .map(|v| v.restriction)
        .collect()
}
use Restriction::{DocMdp, FieldMdp, UsageRights};

#[test]
fn approval_signatures_alone_allow_an_order_and_a_tab_order() {
    check("approval.pdf", &[(Tabs, vec![])]);
    assert_eq!(judged("approval.pdf", Order), vec![]);
}

#[test]
fn an_include_lock_holds_the_fields_a_behaviour_changes_and_no_others() {
    check(
        "form-locked-include.pdf",
        &[
            (Format("name"), vec![FieldMdp]),
            (Calculate("name"), vec![FieldMdp]),
            (Format("address"), vec![]),
            (Calculate("address"), vec![]),
            // Neither names a field: they keep the class rule, which an approval allows.
            (Tabs, vec![]),
        ],
    );
    assert_eq!(judged("form-locked-include.pdf", Order), vec![]);
}

#[test]
fn an_exclude_lock_holds_every_field_it_does_not_name() {
    check(
        "form-locked-exclude.pdf",
        &[
            (Format("name"), vec![]),
            (Format("address"), vec![FieldMdp]),
            (Calculate("address"), vec![FieldMdp]),
            (Tabs, vec![]),
        ],
    );
    assert_eq!(judged("form-locked-exclude.pdf", Order), vec![]);
}

#[test]
fn a_lock_on_every_field_holds_every_behaviour() {
    check("locked-page1.pdf", &[(Format("Name"), vec![FieldMdp]), (Tabs, vec![])]);
    assert_eq!(judged("locked-page1.pdf", Order), vec![]);
}

#[test]
fn a_lock_on_every_field_of_a_signature_only_form_still_allows_a_tab_order() {
    // `locked.pdf` has only a signature field: the lock covers every field, and a tab order names
    // none, so it keeps the class rule an approval allows; `usage-rights.pdf` is the plain UR3 file.
    check("locked.pdf", &[(Tabs, vec![])]);
    check("usage-rights.pdf", &[(Tabs, vec![UsageRights])]);
}

#[test]
fn a_locked_total_is_held_but_the_calculation_order_and_the_other_fields_are_not() {
    check(
        "scripts-locked-total.pdf",
        &[
            (Format("total"), vec![FieldMdp]),
            (Calculate("total"), vec![FieldMdp]),
            (Format("qty"), vec![]),
            (Order, vec![]),
            (Tabs, vec![]),
        ],
    );
}

#[test]
fn certification_forbids_every_one_of_them_at_every_level() {
    let p2 = DocMdp(DocMdpPermission::FormFill);
    check("form-certified-p2.pdf", &[(Format("name"), vec![p2]), (Tabs, vec![p2])]);
    let p1 = DocMdp(DocMdpPermission::NoChanges);
    check("certified-p1.pdf", &[(Tabs, vec![p1])]);
    let p3 = DocMdp(DocMdpPermission::Annotate);
    check("certified-p3.pdf", &[(Tabs, vec![p3])]);
    check("certified-p2.pdf", &[(Tabs, vec![p2])]);
    // None of these forms has a calculation, so an order changes nothing there: the verdict is the
    // planner's before the op, which is the class rule.
    for (name, expected) in [
        ("form-certified-p2.pdf", p2),
        ("certified-p1.pdf", p1),
        ("certified-p3.pdf", p3),
        ("certified-p2.pdf", p2),
    ] {
        assert_eq!(judged(name, Order), vec![expected], "{name}");
    }
}

#[test]
fn usage_rights_grant_no_right_to_change_a_behaviour_or_an_order() {
    for name in ["usage-rights-form-add.pdf", "usage-rights-form-delete.pdf"] {
        check(name, &[(Format("Name"), vec![UsageRights]), (Tabs, vec![UsageRights])]);
        assert_eq!(judged(name, Order), vec![UsageRights], "{name}");
    }
}

#[test]
fn a_change_outside_every_lock_saves_incrementally_and_keeps_the_signature() {
    for (name, real) in [
        ("form-locked-include.pdf", Format("address")),
        ("form-locked-include.pdf", Tabs),
        ("scripts-locked-total.pdf", Format("qty")),
        ("scripts-locked-total.pdf", Order),
        ("scripts-locked-total.pdf", Tabs),
    ] {
        let mut doc = signed(name);
        let made = op(&doc, real);
        doc.apply_all(Origin::Local, [made]).unwrap();
        let mut out = Vec::new();
        let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
        let original = fixture(&format!("signed/{name}"));
        assert_eq!(
            (report.invalidated().len(), out.starts_with(&original)),
            (0, true),
            "{name} {real:?}"
        );
    }
}

#[test]
fn a_locked_field_is_refused_without_the_override() {
    let mut doc = signed("form-locked-include.pdf");
    let made = op(&doc, Format("name"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let refused = doc.save(&mut Vec::new(), &SaveOptions::new()).map_err(|e| e.code());
    assert_eq!(refused, Err("would-invalidate-signatures"));
}
