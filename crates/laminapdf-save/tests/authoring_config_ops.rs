//! The planner's verdicts on the real `UpdateFieldDef`, `RenameField`, `MoveWidget`, `AddWidget`
//! and `RemoveWidget` (E9e) on the signed fixtures: the rules of E9 plan §5 and ADR 0007 §13, before
//! the op applies (`would_violate`) and at save time. A misclassified op is a security bug, so each
//! case must agree both ways and give the verdict of the plan.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{FieldKind, UserSpaceRect};
use laminapdf_ops::{
    AddWidget, CreateField, Document, FieldSpec, ModificationClass, MoveWidget, Op, Origin, RemoveWidget, RenameField,
    UpdateFieldDef, WidgetSpec,
};
use laminapdf_save::{DocMdpPermission, Restriction, Save, SaveOptions, SavePlanner};

fn signed(name: &str) -> Document {
    editable(&fixture(&format!("signed/{name}"))).with_appearances(AnnotationAppearances)
}

#[derive(Debug, Clone, Copy)]
enum Real {
    /// `UpdateFieldDef` of the field named so.
    Update(&'static str),
    /// `RenameField` from `.0` to `.1`.
    Rename(&'static str, &'static str),
    /// `MoveWidget` of the first widget of the field named so.
    Move(&'static str),
    /// `AddWidget` to the field named so.
    Add(&'static str),
    /// `RemoveWidget` of the last widget of the field named so.
    Remove(&'static str),
}

fn op(doc: &Document, real: Real) -> Op {
    let form = doc.form().unwrap();
    let field = |name: &str| {
        form.field_named(name)
            .unwrap_or_else(|| panic!("no field {name}"))
            .clone()
    };
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let rect = UserSpaceRect::from_corners(60.0, 60.0, 160.0, 80.0);
    match real {
        Update(name) => UpdateFieldDef::new(field(name).id).with_tooltip("label").into(),
        Rename(from, to) => RenameField::new(field(from).id, to).into(),
        Move(name) => MoveWidget::new(field(name).widgets[0].id.clone(), rect).into(),
        Add(name) => {
            let f = field(name);
            let widget = WidgetSpec::new(page, rect);
            let widget = if f.kind == FieldKind::RadioGroup {
                widget.exporting("extra")
            } else {
                widget
            };
            AddWidget::new(f.id, widget).into()
        }
        Remove(name) => RemoveWidget::new(field(name).widgets.last().unwrap().id.clone()).into(),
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

use Real::{Add, Move, Remove, Rename, Update};
use Restriction::{DocMdp, FieldMdp, SignedWidget, UsageRights};

#[test]
fn approval_signatures_forbid_only_changes_to_the_signed_field() {
    check(
        "approval.pdf",
        &[
            (Update("Sig1"), vec![SignedWidget]),
            (Rename("Sig1", "Renamed"), vec![SignedWidget]),
            (Move("Sig1"), vec![SignedWidget]),
        ],
    );
}

#[test]
fn an_include_lock_holds_the_fields_it_lists_through_every_op() {
    check(
        "form-locked-include.pdf",
        &[
            (Update("name"), vec![FieldMdp]),
            (Update("address"), vec![]),
            (Rename("name", "renamed"), vec![FieldMdp]),
            (Rename("address", "addr"), vec![]),
            (Move("agree"), vec![FieldMdp]),
            (Move("address"), vec![]),
            (Add("name"), vec![FieldMdp]),
            (Add("address"), vec![]),
            (Remove("colour"), vec![]),
            (Update("Sig1"), vec![SignedWidget]),
        ],
    );
}

#[test]
fn a_rename_into_a_lock_is_held_by_the_new_name() {
    // The lock lists `agree`, which it reads as any run of whole components (lock.rs): a field
    // renamed to `person.agree` joins what the lock holds, and one renamed to `person.other` doesn't.
    check(
        "form-locked-include.pdf",
        &[
            (Rename("address", "person.agree"), vec![FieldMdp]),
            (Rename("address", "person.other"), vec![]),
        ],
    );
}

#[test]
fn an_exclude_lock_covers_every_field_it_does_not_name() {
    check(
        "form-locked-exclude.pdf",
        &[
            (Update("name"), vec![]),
            (Update("address"), vec![FieldMdp]),
            // The new name is covered too: a name the lock doesn't list is one it holds.
            (Rename("name", "renamed"), vec![FieldMdp]),
            (Rename("address", "addr"), vec![FieldMdp]),
            (Move("name"), vec![]),
            (Move("address"), vec![FieldMdp]),
            (Add("address"), vec![FieldMdp]),
        ],
    );
}

#[test]
fn a_lock_on_all_fields_holds_the_signature_field_too() {
    let all = vec![SignedWidget, FieldMdp];
    check(
        "locked.pdf",
        &[
            (Update("Sig1"), all.clone()),
            (Move("Sig1"), all.clone()),
            (Rename("Sig1", "Renamed"), all),
        ],
    );
}

#[test]
fn certification_holds_the_signature_field_at_every_level() {
    let p = |permission| vec![DocMdp(permission), SignedWidget];
    check(
        "certified-p1.pdf",
        &[(Rename("Sig1", "x"), p(DocMdpPermission::NoChanges))],
    );
    check(
        "certified-p3.pdf",
        &[
            (Update("Sig1"), p(DocMdpPermission::Annotate)),
            (Move("Sig1"), p(DocMdpPermission::Annotate)),
        ],
    );
    check("certified-p2.pdf", &[(Move("Sig1"), p(DocMdpPermission::FormFill))]);
}

#[test]
fn a_radio_group_made_into_a_check_box_group_keeps_its_options_aligned() {
    use common::save::ModeSaves as _;
    let mut doc = editable(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances);
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let widget = |y: f64, export: &str| {
        WidgetSpec::new(page.clone(), UserSpaceRect::from_corners(100.0, y, 116.0, y + 16.0)).exporting(export)
    };
    let group = CreateField::new(
        "size",
        FieldSpec::radio_group(),
        vec![
            widget(700.0, "one"),
            widget(660.0, "two words"),
            widget(620.0, "three words"),
        ],
    );
    doc.apply_all(Origin::Local, [group.into()]).unwrap();
    let mut bytes = Vec::new();
    doc.save_incremental(&mut bytes, &SaveOptions::new()).unwrap();
    // Radio and NoToggleToOff off: the same buttons are a check box group whose states are places.
    let text = String::from_utf8_lossy(&bytes).replacen("/Ff 49152", "/Ff 0", 1);
    let mut doc = editable(text.as_bytes()).with_appearances(AnnotationAppearances);
    let size = doc.form().unwrap().field_named("size").unwrap().clone();
    assert_eq!(
        (size.kind, size.on_states()),
        (FieldKind::CheckBox, vec!["0", "1", "2"])
    );
    doc.apply_all(Origin::Local, [RemoveWidget::new(size.widgets[0].id.clone()).into()])
        .unwrap();
    let now = doc.form().unwrap().field_named("size").unwrap().clone();
    let exports: Vec<&str> = now.options.iter().map(|o| o.export.as_str()).collect();
    assert_eq!(
        (exports, now.on_states()),
        (vec!["two words", "three words"], vec!["0", "1"])
    );
}

#[test]
fn a_lock_on_all_fields_holds_every_field() {
    check(
        "locked-page1.pdf",
        &[(Update("Name"), vec![FieldMdp]), (Move("Name"), vec![FieldMdp])],
    );
}

#[test]
fn certification_forbids_every_authoring_op() {
    let p2 = DocMdp(DocMdpPermission::FormFill);
    check(
        "form-certified-p2.pdf",
        &[
            (Update("name"), vec![p2]),
            (Rename("name", "renamed"), vec![p2]),
            (Move("name"), vec![p2]),
            (Add("name"), vec![p2]),
            (Remove("colour"), vec![p2]),
            (Update("Sig1"), vec![p2, SignedWidget]),
        ],
    );
    let p1 = DocMdp(DocMdpPermission::NoChanges);
    check(
        "certified-p1.pdf",
        &[
            (Update("Sig1"), vec![p1, SignedWidget]),
            (Move("Sig1"), vec![p1, SignedWidget]),
        ],
    );
    let p3 = DocMdp(DocMdpPermission::Annotate);
    check("certified-p3.pdf", &[(Rename("Sig1", "x"), vec![p3, SignedWidget])]);
}

#[test]
fn usage_rights_grant_no_right_to_change_a_field() {
    for name in ["usage-rights-form-add.pdf", "usage-rights-form-delete.pdf"] {
        check(
            name,
            &[
                (Update("Name"), vec![UsageRights]),
                (Rename("Name", "Other"), vec![UsageRights]),
                (Move("Name"), vec![UsageRights]),
                (Add("Name"), vec![UsageRights]),
            ],
        );
    }
}

#[test]
fn a_field_changed_outside_every_lock_saves_incrementally_and_keeps_the_signature() {
    for real in [
        Update("address"),
        Rename("address", "addr"),
        Move("address"),
        Add("address"),
        Remove("colour"),
    ] {
        let mut doc = signed("form-locked-include.pdf");
        let made = op(&doc, real);
        doc.apply_all(Origin::Local, [made]).unwrap();
        let mut out = Vec::new();
        let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
        let original = fixture("signed/form-locked-include.pdf");
        assert_eq!(
            (report.invalidated().len(), out.starts_with(&original)),
            (0, true),
            "{real:?}"
        );
    }
}

#[test]
fn a_locked_field_is_refused_without_the_override() {
    let mut doc = signed("form-locked-include.pdf");
    let made = op(&doc, Rename("name", "renamed"));
    doc.apply_all(Origin::Local, [made]).unwrap();
    let refused = doc.save(&mut Vec::new(), &SaveOptions::new()).map_err(|e| e.code());
    assert_eq!(refused, Err("would-invalidate-signatures"));
}
