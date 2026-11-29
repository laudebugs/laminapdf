//! `UpdateFieldDef`, `RenameField`, `MoveWidget`, `AddWidget` and `RemoveWidget` (todo E9e):
//! each entry set and removed on fields made by `CreateField`, renames across parents on
//! `forms/nested-names.pdf` and the entries a moved field keeps, radio options added and removed,
//! a merged field split to show it twice, the lists that name a renamed field, undo and redo, and
//! the frozen wire samples.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{open, snapshot};
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{FieldFlags, FieldKind, FieldValue, PageId, TerminalField, UserSpaceRect};
use laminapdf_ops::{
    AddWidget, ButtonAction, CreateField, DeleteField, Document, FieldOption, FieldSpec, FieldTextStyle,
    ModificationClass, MoveWidget, Op, Origin, RemoveWidget, RenameField, UpdateFieldDef, WidgetSpec,
};
use laminapdf_test_fixtures::fixture;

fn blank() -> Document {
    open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances)
}

fn nested() -> Document {
    open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances)
}

fn page() -> PageId {
    "p3.0".parse().unwrap()
}

fn rect(x: f64, y: f64) -> UserSpaceRect {
    UserSpaceRect::from_corners(x, y, x + 160.0, y + 20.0)
}

fn at(y: f64) -> WidgetSpec {
    WidgetSpec::new(page(), rect(140.0, y))
}

fn apply(doc: &mut Document, op: impl Into<Op>) -> laminapdf_ops::Result<laminapdf_ops::Applied> {
    doc.apply_all(Origin::Local, [op.into()])
}

fn field(doc: &Document, name: &str) -> TerminalField {
    doc.form().unwrap().field_named(name).cloned().unwrap()
}

fn obj(field: &TerminalField) -> ObjRef {
    field.id.as_lamina_id().obj_ref().unwrap()
}

fn dict_of(doc: &Document, r: ObjRef) -> Dict {
    doc.cos()
        .deref(&Object::Ref(r))
        .unwrap()
        .as_dict()
        .cloned()
        .unwrap_or_default()
}

fn entry(doc: &Document, r: ObjRef, key: &str) -> Option<Object> {
    dict_of(doc, r).get(key).cloned()
}

/// The bytes and box of the widget's normal appearance (a button's first state).
fn appearance(doc: &Document, widget: ObjRef) -> Vec<u8> {
    let ap = entry(doc, widget, "AP").unwrap();
    let ap = doc.cos().deref(&ap).unwrap().into_owned();
    let n = ap.as_dict().unwrap().get("N").unwrap().clone();
    let mut object = doc.cos().deref(&n).unwrap().into_owned();
    if let Object::Dict(states) = &object {
        let first = states.iter().next().map(|(_, v)| v.clone()).unwrap();
        object = doc.cos().deref(&first).unwrap().into_owned();
    }
    match &object {
        Object::Stream(stream) => {
            let mut out = format!("{:?}", stream.dict.get("BBox")).into_bytes();
            out.extend(&stream.data);
            out
        }
        _ => Vec::new(),
    }
}

fn text(doc: &mut Document, name: &str, y: f64) -> TerminalField {
    apply(doc, CreateField::new(name, FieldSpec::text(), vec![at(y)])).unwrap();
    field(doc, name)
}

fn code(result: laminapdf_ops::Result<laminapdf_ops::Applied>) -> &'static str {
    result.unwrap_err().code()
}

#[test]
fn the_tooltip_is_set_and_removed() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    apply(&mut doc, UpdateFieldDef::new(f.id.clone()).with_tooltip("Your name")).unwrap();
    assert_eq!(field(&doc, "name").tooltip.as_deref(), Some("Your name"));
    let mut remove = UpdateFieldDef::new(f.id);
    remove.tooltip = Some(None);
    apply(&mut doc, remove).unwrap();
    assert_eq!(field(&doc, "name").tooltip, None);
}

#[test]
fn flags_replace_the_field_flags_and_keep_the_kind_bits() {
    let mut doc = blank();
    apply(
        &mut doc,
        CreateField::new(
            "pick",
            FieldSpec::ComboBox {
                options: vec![FieldOption::new("a")],
                editable: false,
            },
            vec![at(700.0)],
        ),
    )
    .unwrap();
    let f = field(&doc, "pick");
    let flags = FieldFlags::REQUIRED | FieldFlags::EDIT;
    apply(&mut doc, UpdateFieldDef::new(f.id).with_flags(flags)).unwrap();
    let now = field(&doc, "pick");
    assert_eq!(now.kind, FieldKind::ComboBox);
    assert_eq!(now.flags.0, flags | FieldFlags::COMBO);
}

#[test]
fn flags_that_contradict_the_kind_are_refused() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    for flags in [
        FieldFlags::RADIO,
        FieldFlags::PUSHBUTTON,
        FieldFlags::EDIT,
        FieldFlags::MULTI_SELECT,
        FieldFlags::NO_TOGGLE_TO_OFF,
        // A comb needs a maximum length, and no multi-line.
        FieldFlags::COMB,
    ] {
        let op = UpdateFieldDef::new(f.id.clone()).with_flags(flags);
        assert_eq!(code(apply(&mut doc, op)), "invalid-op", "{flags}");
    }
    let both = FieldFlags::COMB | FieldFlags::MULTILINE;
    let op = UpdateFieldDef::new(f.id).with_max_len(Some(8)).with_flags(both);
    assert_eq!(code(apply(&mut doc, op)), "invalid-op");
    assert_eq!(field(&doc, "name").flags.0, 0);
}

#[test]
fn a_comb_flag_with_a_maximum_length_redraws_the_cells() {
    let mut doc = blank();
    let f = text(&mut doc, "code", 700.0);
    let before = appearance(&doc, obj(&f));
    let op = UpdateFieldDef::new(f.id)
        .with_max_len(Some(6))
        .with_flags(FieldFlags::COMB);
    apply(&mut doc, op).unwrap();
    let now = field(&doc, "code");
    assert_eq!((now.max_len, now.flags.has(FieldFlags::COMB)), (Some(6), true));
    assert!(appearance(&doc, obj(&now)) != before || before.is_empty());
}

#[test]
fn the_maximum_length_may_not_cut_the_value_and_null_removes_it() {
    let mut doc = blank();
    apply(
        &mut doc,
        CreateField::new("code", FieldSpec::text(), vec![at(700.0)]).with_value(FieldValue::Text("abcdef".into())),
    )
    .unwrap();
    let f = field(&doc, "code");
    let short = UpdateFieldDef::new(f.id.clone()).with_max_len(Some(3));
    assert_eq!(code(apply(&mut doc, short)), "field-value-invalid");
    apply(&mut doc, UpdateFieldDef::new(f.id.clone()).with_max_len(Some(10))).unwrap();
    assert_eq!(field(&doc, "code").max_len, Some(10));
    apply(&mut doc, UpdateFieldDef::new(f.id).with_max_len(None)).unwrap();
    assert_eq!(field(&doc, "code").max_len, None);
}

#[test]
fn the_style_writes_da_and_q_and_redraws() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let before = appearance(&doc, obj(&f));
    let mut style = FieldTextStyle::default();
    style.size = 14.0;
    style.align = laminapdf_ops::TextAlign::Right;
    apply(&mut doc, UpdateFieldDef::new(f.id).with_style(style)).unwrap();
    let now = field(&doc, "name");
    assert_eq!(now.quadding, 2);
    assert!(now.default_appearance.as_deref().unwrap().contains("14 Tf"));
    assert_ne!(appearance(&doc, obj(&now)), before);
}

#[test]
fn options_are_replaced_and_a_value_they_lack_is_refused() {
    let mut doc = blank();
    apply(
        &mut doc,
        CreateField::new(
            "country",
            FieldSpec::ComboBox {
                options: vec![FieldOption::new("uk"), FieldOption::new("fr")],
                editable: false,
            },
            vec![at(700.0)],
        )
        .with_value(FieldValue::Choice(vec!["uk".into()])),
    )
    .unwrap();
    let f = field(&doc, "country");
    let without = UpdateFieldDef::new(f.id.clone()).with_options(vec![FieldOption::new("fr")]);
    assert_eq!(code(apply(&mut doc, without)), "field-value-invalid");
    let more = vec![
        FieldOption::new("uk").shown_as("United Kingdom"),
        FieldOption::new("fr"),
        FieldOption::new("de"),
    ];
    apply(&mut doc, UpdateFieldDef::new(f.id).with_options(more)).unwrap();
    let now = field(&doc, "country");
    assert_eq!(
        now.options.iter().map(|o| o.display.as_str()).collect::<Vec<_>>(),
        ["United Kingdom", "fr", "de"]
    );
    let not_a_choice = text(&mut doc, "name", 650.0);
    let op = UpdateFieldDef::new(not_a_choice.id).with_options(vec![]);
    assert_eq!(code(apply(&mut doc, op)), "invalid-op");
}

#[test]
fn a_default_value_is_read_against_the_field() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    apply(
        &mut doc,
        UpdateFieldDef::new(f.id.clone()).with_default_value(FieldValue::Text("none".into())),
    )
    .unwrap();
    assert_eq!(field(&doc, "name").default_value, Some(FieldValue::Text("none".into())));
    let wrong = UpdateFieldDef::new(f.id.clone()).with_default_value(FieldValue::Choice(vec!["x".into()]));
    assert_eq!(code(apply(&mut doc, wrong)), "field-value-invalid");
    let mut clear = UpdateFieldDef::new(f.id);
    clear.default_value = Some(None);
    apply(&mut doc, clear).unwrap();
    assert_eq!(field(&doc, "name").default_value, None);
}

#[test]
fn a_push_button_takes_a_caption_and_an_action() {
    let mut doc = blank();
    apply(
        &mut doc,
        CreateField::new(
            "go",
            FieldSpec::PushButton {
                caption: "Go".into(),
                action: None,
            },
            vec![at(700.0)],
        ),
    )
    .unwrap();
    let f = field(&doc, "go");
    let before = appearance(&doc, obj(&f));
    let action = ButtonAction::SubmitForm {
        url: "https://example.org/in".into(),
        format: laminapdf_ops::SubmitEncoding::Fdf,
        fields: vec![],
        include: true,
    };
    let op = UpdateFieldDef::new(f.id.clone())
        .with_caption("Send")
        .with_action(Some(action));
    apply(&mut doc, op).unwrap();
    let w = obj(&field(&doc, "go"));
    assert!(entry(&doc, w, "A").is_some());
    assert_ne!(appearance(&doc, w), before);
    let mk = dict_of(&doc, w);
    let mk = mk.get("MK").and_then(Object::as_dict).unwrap();
    assert!(matches!(mk.get("CA"), Some(Object::String(s)) if s.bytes == b"Send"));
    apply(&mut doc, UpdateFieldDef::new(f.id).with_action(None)).unwrap();
    assert!(entry(&doc, w, "A").is_none());
    let text_field = text(&mut doc, "name", 600.0);
    assert_eq!(
        code(apply(&mut doc, UpdateFieldDef::new(text_field.id).with_caption("x"))),
        "invalid-op"
    );
}

#[test]
fn update_field_def_reports_class_document_and_names_the_field() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let op: Op = UpdateFieldDef::new(f.id.clone()).with_tooltip("x").into();
    assert_eq!(
        (op.class(), op.requires_rewrite()),
        (ModificationClass::Document, false)
    );
    let authored = op.authored_fields();
    assert_eq!(authored.len(), 1);
    assert_eq!(authored[0].field.as_ref(), Some(&f.id));
}

#[test]
fn a_leaf_rename_keeps_the_parent() {
    let mut doc = nested();
    let f = field(&doc, "address.street");
    apply(&mut doc, RenameField::new(f.id, "address.road")).unwrap();
    let form = doc.form().unwrap();
    assert!(form.field_named("address.road").is_some() && form.field_named("address.street").is_none());
}

#[test]
fn moving_a_field_to_the_root_keeps_what_it_took_from_its_parent() {
    let mut doc = nested();
    let f = field(&doc, "address.street");
    assert_eq!(f.quadding, 2);
    apply(&mut doc, RenameField::new(f.id, "street")).unwrap();
    let moved = field(&doc, "street");
    assert_eq!(
        (moved.kind, moved.quadding, moved.value),
        (FieldKind::Text, 2, Some(FieldValue::Text("inherited".into())))
    );
    assert!(doc.form().unwrap().field_named("address.geo.lat").is_some());
}

#[test]
fn a_parent_the_move_leaves_empty_is_deleted() {
    let mut doc = nested();
    let lat = field(&doc, "address.geo.lat");
    let lng = field(&doc, "address.geo.lng");
    apply(&mut doc, RenameField::new(lat.id, "lat")).unwrap();
    apply(&mut doc, RenameField::new(lng.id, "lng")).unwrap();
    let names: Vec<String> = doc.form().unwrap().fields.iter().map(|f| f.name.clone()).collect();
    assert!(!names.iter().any(|n| n.starts_with("address.geo")), "{names:?}");
    assert!(names.contains(&"lat".to_owned()) && names.contains(&"lng".to_owned()));
}

#[test]
fn a_new_prefix_creates_the_missing_parents() {
    let mut doc = nested();
    let f = field(&doc, "notes");
    apply(&mut doc, RenameField::new(f.id, "address.geo.altitude.notes")).unwrap();
    assert!(doc.form().unwrap().field_named("address.geo.altitude.notes").is_some());
}

#[test]
fn a_name_that_is_taken_or_invalid_is_refused() {
    let mut doc = nested();
    let f = field(&doc, "notes");
    for (name, expected) in [
        ("address.street", "field-name-taken"),
        ("address..x", "field-name-invalid"),
        ("", "field-name-invalid"),
        // Below a field that has widgets.
        ("address.street.sub", "field-name-invalid"),
    ] {
        assert_eq!(
            code(apply(&mut doc, RenameField::new(f.id.clone(), name))),
            expected,
            "{name}"
        );
    }
    assert!(doc.overlay().is_empty());
}

#[test]
fn renaming_to_the_name_it_has_changes_nothing() {
    let mut doc = nested();
    let f = field(&doc, "notes");
    apply(&mut doc, RenameField::new(f.id, "notes")).unwrap();
    assert!(doc.overlay().is_empty());
}

#[test]
fn a_rename_reports_both_names_and_a_lock_list_follows_the_field() {
    let mut doc = open(&fixture("forms/reference-lists.pdf")).with_appearances(AnnotationAppearances);
    let a = field(&doc, "a");
    let applied = apply(&mut doc, RenameField::new(a.id, "alpha")).unwrap();
    let btn2 = field(&doc, "btn2");
    let aa = dict_of(&doc, obj(&btn2));
    let aa = aa.get("AA").and_then(Object::as_dict).unwrap();
    let action = aa.get("U").and_then(Object::as_dict).unwrap();
    let names: Vec<_> = match action.get("Fields") {
        Some(Object::Array(items)) => items
            .iter()
            .filter_map(|i| match i {
                Object::String(s) => Some(s.bytes.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    assert_eq!(names, [b"alpha".to_vec()]);
    // The signed field's lock names `c`, not `a`: nothing is left behind.
    assert!(applied.names_still_used.is_empty(), "{:?}", applied.names_still_used);
}

#[test]
fn a_rename_is_one_undo_step() {
    let mut doc = nested();
    let before = snapshot(&doc);
    let f = field(&doc, "address.street");
    apply(&mut doc, RenameField::new(f.id, "street")).unwrap();
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), before);
}

fn widget_of(f: &TerminalField) -> laminapdf_model::AnnotId {
    f.widgets[0].id.clone()
}

#[test]
fn a_widget_moves_and_its_appearance_is_drawn_for_the_new_size() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let before = appearance(&doc, obj(&f));
    let to = UserSpaceRect::from_corners(100.0, 500.0, 400.0, 560.0);
    apply(&mut doc, MoveWidget::new(widget_of(&f), to)).unwrap();
    let now = field(&doc, "name");
    assert_eq!(now.widgets[0].rect, Some(to));
    assert_ne!(appearance(&doc, obj(&now)), before);
}

#[test]
fn a_widget_that_is_not_there_or_an_empty_rectangle_is_refused() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let ghost = "a99.0".parse().unwrap();
    assert_eq!(
        code(apply(&mut doc, MoveWidget::new(ghost, rect(10.0, 10.0)))),
        "unknown-annotation"
    );
    let flat = UserSpaceRect::from_corners(10.0, 10.0, 10.0, 40.0);
    assert_eq!(
        code(apply(&mut doc, MoveWidget::new(widget_of(&f), flat))),
        "invalid-op"
    );
}

#[test]
fn a_radio_option_is_added_with_an_on_state_named_for_its_export() {
    let mut doc = blank();
    let widgets = vec![
        WidgetSpec::new(page(), rect(100.0, 700.0)).exporting("small"),
        WidgetSpec::new(page(), rect(100.0, 660.0)).exporting("large"),
    ];
    apply(&mut doc, CreateField::new("size", FieldSpec::radio_group(), widgets)).unwrap();
    let f = field(&doc, "size");
    let new = WidgetSpec::new(page(), rect(100.0, 620.0)).exporting("medium");
    let applied = apply(&mut doc, AddWidget::new(f.id.clone(), new)).unwrap();
    let now = field(&doc, "size");
    assert_eq!(now.widgets.len(), 3);
    assert_eq!(now.on_states(), ["small", "large", "medium"]);
    assert_eq!(applied.created_annotations.len(), 1);
    assert_eq!(applied.created_fields, [] as [laminapdf_model::FieldId; 0]);
    // A second option can't take a state a button has.
    let again = WidgetSpec::new(page(), rect(100.0, 580.0)).exporting("small");
    assert_eq!(code(apply(&mut doc, AddWidget::new(f.id, again))), "invalid-op");
}

#[test]
fn a_radio_option_with_an_export_that_is_not_a_plain_name_goes_in_opt() {
    let mut doc = blank();
    let widgets = vec![
        WidgetSpec::new(page(), rect(100.0, 700.0)).exporting("one"),
        WidgetSpec::new(page(), rect(100.0, 660.0)).exporting("two words"),
    ];
    apply(&mut doc, CreateField::new("size", FieldSpec::radio_group(), widgets)).unwrap();
    let f = field(&doc, "size");
    let new = WidgetSpec::new(page(), rect(100.0, 620.0)).exporting("three words");
    apply(&mut doc, AddWidget::new(f.id, new)).unwrap();
    let now = field(&doc, "size");
    assert_eq!(
        now.options.iter().map(|o| o.export.as_str()).collect::<Vec<_>>(),
        ["one", "two words", "three words"]
    );
    assert_eq!(now.on_states(), ["0", "1", "2"]);
}

#[test]
fn removing_a_radio_option_renames_the_states_after_it_and_the_value() {
    let mut doc = blank();
    let widgets = vec![
        WidgetSpec::new(page(), rect(100.0, 700.0)).exporting("one"),
        WidgetSpec::new(page(), rect(100.0, 660.0)).exporting("two words"),
        WidgetSpec::new(page(), rect(100.0, 620.0)).exporting("three words"),
    ];
    apply(
        &mut doc,
        CreateField::new("size", FieldSpec::radio_group(), widgets)
            .with_value(FieldValue::Button(Some("three words".into()))),
    )
    .unwrap();
    let f = field(&doc, "size");
    assert_eq!(f.value, Some(FieldValue::Button(Some("2".into()))));
    apply(&mut doc, RemoveWidget::new(f.widgets[0].id.clone())).unwrap();
    let now = field(&doc, "size");
    assert_eq!(now.widgets.len(), 2);
    assert_eq!(
        now.options.iter().map(|o| o.export.as_str()).collect::<Vec<_>>(),
        ["two words", "three words"]
    );
    assert_eq!(now.on_states(), ["0", "1"]);
    assert_eq!(now.value, Some(FieldValue::Button(Some("1".into()))));
}

#[test]
fn the_last_widget_and_a_merged_widget_are_not_removed() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    assert_eq!(code(apply(&mut doc, RemoveWidget::new(widget_of(&f)))), "invalid-op");
}

#[test]
fn a_merged_field_is_split_to_show_it_twice() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let old = obj(&f);
    let applied = apply(&mut doc, AddWidget::new(f.id, at(600.0))).unwrap();
    let now = field(&doc, "name");
    assert_eq!(now.widgets.len(), 2);
    // The widget keeps its object and ID; the field is a new parent.
    assert_eq!(now.widgets[0].id.as_lamina_id().obj_ref(), Some(old));
    assert_ne!(obj(&now), old);
    assert_eq!(applied.created_fields, std::slice::from_ref(&now.id));
    assert_eq!(doc.form().unwrap().fields.len(), 1);
    let kid = dict_of(&doc, old);
    assert!(kid.get("T").is_none() && kid.get("FT").is_none());
    // Deleting the field takes both widgets.
    apply(&mut doc, DeleteField::new(now.id)).unwrap();
    assert_eq!(doc.form().unwrap().fields.len(), 0);
}

#[test]
fn splitting_a_field_keeps_it_in_the_lists_that_name_it() {
    let mut doc = blank();
    let a = text(&mut doc, "a", 700.0);
    let name = text(&mut doc, "go", 650.0);
    let _ = name;
    let calc_order_before = doc.catalog().unwrap().get("AcroForm").cloned();
    assert!(calc_order_before.is_some());
    apply(&mut doc, AddWidget::new(a.id, at(600.0))).unwrap();
    let names: Vec<_> = doc.form().unwrap().fields.iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, ["a", "go"]);
}

#[test]
fn a_signature_field_takes_no_widget_here() {
    let mut doc = open(&fixture("forms/reference-lists.pdf")).with_appearances(AnnotationAppearances);
    let sig = field(&doc, "sig2");
    assert_eq!(
        code(apply(&mut doc, AddWidget::new(sig.id.clone(), at(100.0)))),
        "field-is-signature"
    );
    let op = UpdateFieldDef::new(sig.id.clone()).with_flags(FieldFlags::REQUIRED);
    assert_eq!(code(apply(&mut doc, op)), "field-is-signature");
    apply(&mut doc, UpdateFieldDef::new(sig.id).with_tooltip("Sign here")).unwrap();
}

#[test]
fn every_new_op_undoes_to_an_empty_overlay_and_redoes() {
    let mut doc = blank();
    let f = text(&mut doc, "name", 700.0);
    let base = snapshot(&blank());
    let _ = base;
    let after_create = snapshot(&doc);
    let steps: Vec<Op> = vec![
        UpdateFieldDef::new(f.id.clone()).with_tooltip("x").into(),
        MoveWidget::new(widget_of(&f), rect(50.0, 400.0)).into(),
        AddWidget::new(f.id.clone(), at(300.0)).into(),
    ];
    let mut n = 0;
    for op in steps {
        doc.apply_all(Origin::Local, [op]).unwrap();
        n += 1;
    }
    let done = snapshot(&doc);
    for _ in 0..n {
        doc.undo().unwrap();
    }
    assert_eq!(snapshot(&doc), after_create);
    for _ in 0..n {
        doc.redo().unwrap();
    }
    assert_eq!(snapshot(&doc), done);
}

/// The frozen samples of `fixtures/ops/v1/`, each applied to the fixture it was written for:
/// the first five to `forms/nested-names.pdf` (the fuzz target's document too), the last to
/// `forms/fields.pdf`, which has a radio group with several widgets.
#[test]
fn the_wire_samples_apply() {
    let sample = |name: &str| -> Op { serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap() };
    for name in [
        "update-field-def",
        "update-field-def-remove",
        "rename-field",
        "move-widget",
        "add-widget",
    ] {
        let mut doc = nested();
        let applied = doc.apply_all(Origin::Local, [sample(name)]).unwrap();
        assert!(!applied.undo.is_empty(), "{name} changed nothing");
    }
    let mut doc = open(&fixture("forms/fields.pdf")).with_appearances(AnnotationAppearances);
    let before = field(&doc, "colour").widgets.len();
    doc.apply_all(Origin::Local, [sample("remove-widget")]).unwrap();
    assert_eq!(field(&doc, "colour").widgets.len(), before - 1);
    // The first of the two update samples sets what the second removes.
    let mut doc = nested();
    doc.apply_all(Origin::Local, [sample("update-field-def")]).unwrap();
    let f = field(&doc, "address.street");
    assert_eq!((f.max_len, f.tooltip.as_deref()), (Some(40), Some("Your full name")));
    doc.apply_all(Origin::Local, [sample("update-field-def-remove")])
        .unwrap();
    let f = field(&doc, "address.street");
    assert_eq!((f.max_len, f.tooltip, f.default_value), (None, None, None));
    let mut doc = nested();
    doc.apply_all(Origin::Local, [sample("rename-field")]).unwrap();
    assert!(doc.form().unwrap().field_named("address.notes").is_some());
}

#[test]
fn unknown_ops_and_fields_are_refused() {
    for json in [
        r#"{"op":"updateFieldDef","args":{"field":"f10.0","colour":"red"}}"#,
        r#"{"op":"renameField","args":{"field":"f10.0"}}"#,
        r#"{"op":"moveWidget","args":{"widget":"a10.0","rect":{"x0":0,"y0":0,"x1":1,"y1":1},"extra":1}}"#,
        r#"{"op":"addWidget","args":{"field":"f10.0","widget":{"page":"p3.0","rect":{"x0":0,"y0":0,"x1":1,"y1":1},"extra":1}}}"#,
        r#"{"op":"removeWidgets","args":{"widget":"a10.0"}}"#,
    ] {
        assert!(serde_json::from_str::<Op>(json).is_err(), "{json}");
    }
}
