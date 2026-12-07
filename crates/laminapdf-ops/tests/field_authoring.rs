//! `CreateField` and `DeleteField` (todo E9b): each kind of field on `forms/blank-page.pdf`, names
//! and their clashes on `forms/nested-names.pdf`, the form's creation, appearances, tagging on
//! `forms/tagged-form.pdf`, deletion with its parents and `/CO`, undo and redo, a field made with
//! a format, and the frozen wire samples.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{open, snapshot};
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::Object;
use laminapdf_model::{FieldBehaviour, FieldKind, FieldValue, PageId, TerminalField, UserSpaceRect};
use laminapdf_ops::{
    ButtonAction, CreateField, DeleteField, Document, Error, FieldOption, FieldSpec, FieldTextStyle, FormRight,
    FormatSpec, ModificationClass, Op, Origin, SubmitEncoding, UndoOutcome, WidgetSpec,
};
use laminapdf_test_fixtures::fixture;

fn blank() -> Document {
    open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances)
}

fn page() -> PageId {
    "p3.0".parse().unwrap()
}

fn at(y: f64) -> WidgetSpec {
    WidgetSpec::new(page(), UserSpaceRect::from_corners(140.0, y, 300.0, y + 20.0))
}

fn square(x: f64, y: f64) -> WidgetSpec {
    WidgetSpec::new(page(), UserSpaceRect::from_corners(x, y, x + 16.0, y + 16.0))
}

fn create(doc: &mut Document, op: CreateField) -> laminapdf_ops::Result<laminapdf_ops::Applied> {
    doc.apply_all(Origin::Local, [Op::from(op)])
}

fn field(doc: &Document, name: &str) -> TerminalField {
    doc.form().unwrap().field_named(name).cloned().unwrap()
}

fn entry(doc: &Document, r: laminapdf_cos::ObjRef, key: &str) -> Option<Object> {
    let reference = Object::Ref(r);
    let object = doc.cos().deref(&reference).unwrap();
    object.as_dict().and_then(|d| d.get(key).cloned())
}

fn obj(id: &laminapdf_model::FieldId) -> laminapdf_cos::ObjRef {
    id.as_lamina_id().obj_ref().unwrap()
}

fn catalog_entry(doc: &Document, key: &str) -> Option<Object> {
    doc.catalog().unwrap().get(key).cloned()
}

fn acro(doc: &Document) -> laminapdf_cos::Dict {
    let value = catalog_entry(doc, "AcroForm").unwrap();
    doc.cos().deref(&value).unwrap().as_dict().unwrap().clone()
}

fn error_code(result: laminapdf_ops::Result<laminapdf_ops::Applied>) -> &'static str {
    result.unwrap_err().code()
}

#[test]
fn the_first_field_creates_the_form_with_a_default_da_and_dr_and_never_need_appearances() {
    let mut doc = blank();
    create(&mut doc, CreateField::new("name", FieldSpec::text(), vec![at(700.0)])).unwrap();
    let acro = acro(&doc);
    let fonts = doc
        .cos()
        .deref(acro.get("DR").unwrap())
        .unwrap()
        .as_dict()
        .unwrap()
        .clone();
    let fonts = doc
        .cos()
        .deref(fonts.get("Font").unwrap())
        .unwrap()
        .as_dict()
        .unwrap()
        .clone();
    assert_eq!(
        (
            acro.get("NeedAppearances").is_none(),
            acro.get("DA").is_some(),
            fonts.get("Helv").is_some(),
            fonts.get("ZaDb").is_some(),
            doc.form().unwrap().fields.len()
        ),
        (true, true, true, true, 1)
    );
}

#[test]
fn a_text_field_is_merged_with_its_widget_and_has_an_appearance_da_and_tooltip() {
    let mut doc = blank();
    let op = CreateField::new(
        "name",
        FieldSpec::Text {
            max_len: Some(20),
            comb: false,
        },
        vec![at(700.0)],
    )
    .with_tooltip("Your name")
    .with_value(FieldValue::Text("Ada".into()))
    .with_style(FieldTextStyle::default());
    let applied = create(&mut doc, op).unwrap();
    let f = field(&doc, "name");
    let r = obj(&f.id);
    assert_eq!(
        (
            f.kind,
            f.tooltip.as_deref(),
            f.value,
            f.max_len,
            f.widgets.len(),
            f.widgets[0].id.as_lamina_id().obj_ref(),
            f.widgets[0].page.clone(),
            entry(&doc, r, "AP").is_some(),
            applied.created_fields,
            applied.created_annotations.len(),
            f.default_appearance.as_deref(),
        ),
        (
            FieldKind::Text,
            Some("Your name"),
            Some(FieldValue::Text("Ada".into())),
            Some(20),
            1,
            Some(r),
            Some(page()),
            true,
            vec![f.id.clone()],
            1,
            Some("/Helv 0 Tf 0 g"),
        )
    );
}

#[test]
fn every_kind_of_field_reads_back_with_its_kind_flags_and_options() {
    let mut doc = blank();
    let colours = vec![FieldOption::new("red"), FieldOption::new("g").shown_as("Green")];
    let ops = [
        CreateField::new("check", FieldSpec::CheckBox, vec![square(140.0, 600.0)]),
        CreateField::new(
            "combo",
            FieldSpec::ComboBox {
                options: colours.clone(),
                editable: true,
            },
            vec![at(560.0)],
        ),
        CreateField::new(
            "list",
            FieldSpec::ListBox {
                options: colours,
                multi_select: true,
            },
            vec![at(520.0)],
        ),
        CreateField::new(
            "push",
            FieldSpec::PushButton {
                caption: "Go".into(),
                action: None,
            },
            vec![at(480.0)],
        ),
        CreateField::new("multi", FieldSpec::text(), vec![at(440.0)])
            .with_flags(laminapdf_model::FieldFlags::MULTILINE),
    ];
    for op in ops {
        create(&mut doc, op).unwrap();
    }
    let kinds: Vec<_> = ["check", "combo", "list", "push", "multi"]
        .iter()
        .map(|n| field(&doc, n).kind)
        .collect();
    let combo = field(&doc, "combo");
    let list = field(&doc, "list");
    assert_eq!(
        (
            kinds,
            combo.flags.has(laminapdf_model::FieldFlags::EDIT),
            list.flags.has(laminapdf_model::FieldFlags::MULTI_SELECT),
            list.options
                .iter()
                .map(|o| (o.export.as_str(), o.display.as_str()))
                .collect::<Vec<_>>(),
            field(&doc, "multi").flags.has(laminapdf_model::FieldFlags::MULTILINE),
        ),
        (
            vec![
                FieldKind::CheckBox,
                FieldKind::ComboBox,
                FieldKind::ListBox,
                FieldKind::PushButton,
                FieldKind::Text
            ],
            true,
            true,
            vec![("red", "red"), ("g", "Green")],
            true
        )
    );
}

#[test]
fn a_check_box_has_both_states_and_its_value_is_the_export() {
    let mut doc = blank();
    let op = CreateField::new(
        "agree",
        FieldSpec::CheckBox,
        vec![square(140.0, 600.0).exporting("Agreed")],
    )
    .with_value(FieldValue::Button(Some("Agreed".into())));
    create(&mut doc, op).unwrap();
    let f = field(&doc, "agree");
    assert_eq!(
        (f.value, f.widgets[0].on_state.clone(), f.widgets[0].state.clone()),
        (
            Some(FieldValue::Button(Some("Agreed".into()))),
            Some("Agreed".into()),
            Some("Agreed".into())
        )
    );
}

#[test]
fn a_radio_group_is_a_parent_with_a_kid_per_option_and_an_opt_for_exports_that_are_not_names() {
    let mut doc = blank();
    let op = CreateField::new(
        "country",
        FieldSpec::radio_group(),
        vec![
            square(140.0, 600.0).exporting("uk"),
            square(180.0, 600.0).exporting("United States"),
        ],
    )
    .with_value(FieldValue::Button(Some("United States".into())));
    create(&mut doc, op).unwrap();
    let f = field(&doc, "country");
    assert_eq!(
        (
            f.kind,
            f.widgets.len(),
            f.widgets
                .iter()
                .map(|w| w.on_state.clone().unwrap())
                .collect::<Vec<_>>(),
            f.options.iter().map(|o| o.export.clone()).collect::<Vec<_>>(),
            f.value,
            f.widgets.iter().map(|w| w.state.clone().unwrap()).collect::<Vec<_>>(),
            f.widgets[0].id.as_lamina_id().obj_ref() == Some(obj(&f.id)),
        ),
        (
            FieldKind::RadioGroup,
            2,
            vec!["0".to_owned(), "1".to_owned()],
            vec!["uk".to_owned(), "United States".to_owned()],
            Some(FieldValue::Button(Some("1".into()))),
            vec!["Off".to_owned(), "1".to_owned()],
            false
        )
    );
}

#[test]
fn radio_buttons_with_one_export_value_are_refused() {
    let mut doc = blank();
    let op = CreateField::new(
        "dup",
        FieldSpec::radio_group(),
        vec![square(140.0, 600.0).exporting("a"), square(180.0, 600.0).exporting("a")],
    );
    assert_eq!(
        (error_code(create(&mut doc, op)), doc.overlay().is_empty()),
        ("invalid-op", true)
    );
}

#[test]
fn a_push_button_gets_its_caption_and_a_submit_action() {
    let mut doc = blank();
    let action = ButtonAction::SubmitForm {
        url: "https://example.org/form".into(),
        format: SubmitEncoding::Xfdf,
        fields: vec![],
        include: true,
    };
    let op = CreateField::new(
        "send",
        FieldSpec::PushButton {
            caption: "Send".into(),
            action: Some(action),
        },
        vec![at(480.0)],
    );
    create(&mut doc, op).unwrap();
    let r = obj(&field(&doc, "send").id);
    let a = entry(&doc, r, "A").unwrap();
    let a = a.as_dict().unwrap();
    let ap = entry(&doc, r, "AP").unwrap();
    let mk = entry(&doc, r, "MK").unwrap();
    assert_eq!(
        (
            a.get_name("S").map(<[u8]>::to_vec),
            a.get_int("Flags"),
            ap.as_dict().is_some_and(|d| d.get("N").is_some()),
            mk.as_dict().is_some_and(|d| d.get("CA").is_some()),
        ),
        (Some(b"SubmitForm".to_vec()), Some(32), true, true)
    );
}

#[test]
fn a_reset_button_is_refused_on_a_pdfa_file_and_a_submit_button_is_not() {
    let mut doc = open(&fixture("forms/pdfa-form.pdf")).with_appearances(AnnotationAppearances);
    let pdfa_page: PageId = "p3.0".parse().unwrap();
    let w = || {
        WidgetSpec::new(
            pdfa_page.clone(),
            UserSpaceRect::from_corners(50.0, 600.0, 120.0, 620.0),
        )
    };
    let reset = CreateField::new(
        "reset",
        FieldSpec::PushButton {
            caption: "Reset".into(),
            action: Some(ButtonAction::ResetForm {
                fields: vec![],
                include: true,
            }),
        },
        vec![w()],
    );
    let refused = (error_code(create(&mut doc, reset)), doc.overlay().is_empty());
    let submit = CreateField::new(
        "submit",
        FieldSpec::PushButton {
            caption: "Send".into(),
            action: Some(ButtonAction::SubmitForm {
                url: "https://example.org".into(),
                format: SubmitEncoding::Fdf,
                fields: vec![],
                include: true,
            }),
        },
        vec![w()],
    );
    // The button's caption needs a font that is embedded in a PDF/A file, so give it one.
    let font = doc.add_blob(fixture("fonts/NotoSans-Regular.ttf"));
    let mut submit = submit;
    submit.fonts = vec![font];
    assert_eq!(
        (refused, create(&mut doc, submit).is_ok()),
        (("pdfa-field-actions", true), true)
    );
}

#[test]
fn a_submit_address_that_is_not_http_is_refused() {
    let mut doc = blank();
    let op = CreateField::new(
        "send",
        FieldSpec::PushButton {
            caption: "Send".into(),
            action: Some(ButtonAction::SubmitForm {
                url: "mailto:a@example.org".into(),
                format: SubmitEncoding::Fdf,
                fields: vec![],
                include: true,
            }),
        },
        vec![at(480.0)],
    );
    assert_eq!(error_code(create(&mut doc, op)), "invalid-op");
}

#[test]
fn a_name_a_field_holds_is_taken_and_nothing_is_written() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    let results = ["notes", "address.street", "address", "address.geo"].map(|name| {
        error_code(create(
            &mut doc,
            CreateField::new(name, FieldSpec::text(), vec![w.clone()]),
        ))
    });
    assert_eq!((results, doc.overlay().is_empty()), (["field-name-taken"; 4], true));
}

#[test]
fn an_empty_partial_or_a_name_below_a_terminal_field_is_invalid() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    let results = ["", ".a", "a.", "a..b", "notes.extra", "address.street.more"].map(|name| {
        error_code(create(
            &mut doc,
            CreateField::new(name, FieldSpec::text(), vec![w.clone()]),
        ))
    });
    assert_eq!((results, doc.overlay().is_empty()), (["field-name-invalid"; 6], true));
}

#[test]
fn a_name_reuses_the_non_terminal_fields_on_its_path_and_creates_the_missing_ones() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    create(
        &mut doc,
        CreateField::new("address.geo.alt", FieldSpec::text(), vec![w.clone()]),
    )
    .unwrap();
    create(
        &mut doc,
        CreateField::new("billing.contact.phone", FieldSpec::text(), vec![w]),
    )
    .unwrap();
    let form = doc.form().unwrap();
    let names: Vec<&str> = form.fields.iter().map(|f| f.name.as_str()).collect();
    let alt = obj(&form.field_named("address.geo.alt").unwrap().id);
    let geo = entry(&doc, alt, "Parent").and_then(|p| p.as_ref()).unwrap();
    // `geo` is the field the fixture has, not a new one.
    let geo_name = entry(&doc, geo, "T");
    let root = acro(&doc);
    let roots = doc
        .cos()
        .deref(root.get("Fields").unwrap())
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    assert_eq!(
        (
            names.contains(&"address.geo.alt"),
            names.contains(&"billing.contact.phone"),
            geo.num,
            geo_name.is_some(),
            roots
        ),
        (true, true, 11, true, 3)
    );
}

#[test]
fn creating_a_field_without_a_generator_or_over_a_missing_page_is_refused() {
    let mut plain = open(&fixture("forms/blank-page.pdf"));
    let no_generator = error_code(create(
        &mut plain,
        CreateField::new("a", FieldSpec::text(), vec![at(700.0)]),
    ));
    let mut doc = blank();
    let other: PageId = "p99.0".parse().unwrap();
    let w = WidgetSpec::new(other, UserSpaceRect::from_corners(0.0, 0.0, 10.0, 10.0));
    let no_page = error_code(create(&mut doc, CreateField::new("a", FieldSpec::text(), vec![w])));
    assert_eq!(
        (
            no_generator,
            no_page,
            plain.overlay().is_empty(),
            doc.overlay().is_empty()
        ),
        ("appearance-unavailable", "unknown-page", true, true)
    );
}

#[test]
fn values_that_do_not_fit_the_kind_are_refused_before_anything_is_written() {
    let mut doc = blank();
    let bad = |value| CreateField::new("v", FieldSpec::text(), vec![at(700.0)]).with_value(value);
    let long = CreateField::new(
        "v",
        FieldSpec::Text {
            max_len: Some(2),
            comb: false,
        },
        vec![at(700.0)],
    )
    .with_value(FieldValue::Text("abc".into()));
    let reasons = [create(&mut doc, bad(FieldValue::Button(None))), create(&mut doc, long)].map(|r| match r {
        Err(Error::FieldValueInvalid { reason }) => reason,
        _ => "ok",
    });
    assert_eq!((reasons, doc.overlay().is_empty()), (["kind", "max-len"], true));
}

#[test]
fn a_comb_field_needs_a_maximum_length() {
    let mut doc = blank();
    let op = CreateField::new(
        "code",
        FieldSpec::Text {
            max_len: None,
            comb: true,
        },
        vec![at(700.0)],
    );
    assert_eq!(error_code(create(&mut doc, op)), "invalid-op");
}

fn date(pattern: &str) -> FormatSpec {
    FormatSpec::Date {
        pattern: pattern.into(),
    }
}

/// The date pattern `doc`'s field `name` shows its value in, if any.
fn date_pattern(doc: &Document, name: &str) -> Option<String> {
    match doc.field_behaviour(&field(doc, name)).unwrap().format {
        Some(FieldBehaviour::DateFormat(d)) => Some(d.pattern),
        _ => None,
    }
}

#[test]
fn a_field_made_with_a_format_is_one_step_and_keeps_it_through_a_save() {
    let mut doc = blank();
    let before = snapshot(&doc);
    let op = CreateField::new("visit", FieldSpec::text(), vec![at(700.0)]).with_format(date("mm/dd/yyyy"));
    create(&mut doc, op).unwrap();
    let made = date_pattern(&doc, "visit");
    doc.undo().unwrap();
    let undone = snapshot(&doc) == before;
    doc.redo().unwrap();
    let mut out = Vec::new();
    laminapdf_save::Save::save(&mut doc, &mut out, &laminapdf_save::SaveOptions::new()).unwrap();
    let reopened = date_pattern(&open(&out), "visit");
    assert_eq!(
        (made.as_deref(), reopened.as_deref(), undone),
        (Some("mm/dd/yyyy"), Some("mm/dd/yyyy"), true)
    );
}

#[test]
fn a_format_the_field_or_the_file_cannot_take_is_refused_before_anything_is_written() {
    let mut doc = blank();
    let check = CreateField::new("agree", FieldSpec::CheckBox, vec![square(140.0, 600.0)]).with_format(date("d/m"));
    let empty = CreateField::new("when", FieldSpec::text(), vec![at(700.0)]).with_format(date(""));
    let mut pdfa = open(&fixture("forms/pdfa-form.pdf")).with_appearances(AnnotationAppearances);
    let on_pdfa = CreateField::new("when", FieldSpec::text(), vec![at(700.0)]).with_format(date("d/m"));
    assert_eq!(
        (
            [error_code(create(&mut doc, check)), error_code(create(&mut doc, empty))],
            error_code(create(&mut pdfa, on_pdfa)),
            doc.overlay().is_empty() && pdfa.overlay().is_empty()
        ),
        (["invalid-op", "invalid-op"], "pdfa-field-actions", true)
    );
}

#[test]
fn undo_leaves_the_overlay_empty_and_redo_makes_the_same_bytes() {
    let mut doc = blank();
    let before = snapshot(&doc);
    let op = CreateField::new(
        "country",
        FieldSpec::radio_group(),
        vec![
            square(140.0, 600.0).exporting("uk"),
            square(180.0, 600.0).exporting("us"),
        ],
    )
    .tagged();
    create(&mut doc, op).unwrap();
    let after = snapshot(&doc);
    assert!(matches!(
        doc.undo().unwrap().map(|r| r.outcome),
        Some(UndoOutcome::Applied)
    ));
    let undone = snapshot(&doc);
    doc.redo().unwrap();
    assert_eq!((undone, snapshot(&doc)), (before, after));
}

#[test]
fn a_tagged_file_gets_a_form_element_per_widget_and_deleting_removes_them() {
    let mut doc = open(&fixture("forms/tagged-form.pdf")).with_appearances(AnnotationAppearances);
    let op = CreateField::new("email", FieldSpec::text(), vec![at(650.0)])
        .with_tooltip("Email")
        .tagged();
    create(&mut doc, op).unwrap();
    let f = field(&doc, "email");
    let r = obj(&f.id);
    let key = entry(&doc, r, "StructParent").unwrap().as_int().unwrap();
    let forms = |doc: &Document| {
        doc.structure()
            .unwrap()
            .map_or(0, |tree| tree.elements().iter().filter(|e| e.kind == b"Form").count())
    };
    let with = forms(&doc);
    doc.apply_all(Origin::Local, [Op::from(DeleteField::new(f.id))])
        .unwrap();
    assert_eq!((key >= 2, with, forms(&doc)), (true, 2, 1));
}

#[test]
fn an_untagged_request_leaves_the_structure_tree_alone() {
    let mut doc = open(&fixture("forms/tagged-form.pdf")).with_appearances(AnnotationAppearances);
    create(
        &mut doc,
        CreateField::new("email", FieldSpec::text(), vec![at(650.0)]).untagged(),
    )
    .unwrap();
    let r = obj(&field(&doc, "email").id);
    assert!(entry(&doc, r, "StructParent").is_none());
}

#[test]
fn a_new_field_without_a_tooltip_in_a_pdfua_file_warns() {
    let mut doc = open(&fixture("forms/tagged-form.pdf")).with_appearances(AnnotationAppearances);
    create(
        &mut doc,
        CreateField::new("a", FieldSpec::text(), vec![at(650.0)]).tagged(),
    )
    .unwrap();
    create(
        &mut doc,
        CreateField::new("b", FieldSpec::text(), vec![at(620.0)])
            .with_tooltip("B")
            .tagged(),
    )
    .unwrap();
    let codes: Vec<&str> = laminapdf_ops::pending_conformance_warnings(&doc, doc.pending_changes())
        .unwrap()
        .iter()
        .map(laminapdf_ops::ConformanceWarning::code)
        .collect();
    assert_eq!(codes, vec!["field-label-missing"]);
}

#[test]
fn deleting_a_field_removes_its_widgets_and_the_parents_it_leaves_empty() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let lat = field(&doc, "address.geo.lat").id;
    let lng = field(&doc, "address.geo.lng").id;
    let applied = doc
        .apply_all(
            Origin::Local,
            [Op::from(DeleteField::new(lat)), Op::from(DeleteField::new(lng))],
        )
        .unwrap();
    let names: Vec<String> = doc.form().unwrap().fields.iter().map(|f| f.name.clone()).collect();
    let annots = doc.pages().unwrap().iter().next().unwrap().annots().unwrap().len();
    assert_eq!(
        (
            names,
            applied.still_in_earlier_revisions,
            annots,
            entry(&doc, laminapdf_cos::ObjRef::new(11, 0), "T").is_none()
        ),
        (vec!["address.street".to_owned(), "notes".to_owned()], true, 2, true)
    );
}

#[test]
fn deleting_a_calculated_field_removes_it_from_the_calculation_order() {
    let mut doc = open(&fixture("forms/scripts.pdf")).with_appearances(AnnotationAppearances);
    let sum = field(&doc, "sum");
    let r = obj(&sum.id);
    doc.apply_all(Origin::Local, [Op::from(DeleteField::new(sum.id))])
        .unwrap();
    let co = acro(&doc).get("CO").cloned().unwrap();
    let co = doc.cos().deref(&co).unwrap().as_array().unwrap().to_vec();
    assert!(!co.iter().any(|i| i.as_ref() == Some(r)));
}

#[test]
fn deleting_an_unknown_field_is_refused() {
    let mut doc = blank();
    let id = "f99.0".parse().unwrap();
    assert_eq!(
        doc.apply_all(Origin::Local, [Op::from(DeleteField::new(id))])
            .unwrap_err()
            .code(),
        "unknown-field"
    );
}

#[test]
fn both_ops_are_class_document_judged_by_the_form_rights_and_need_no_rewrite() {
    let create = Op::from(CreateField::new("a", FieldSpec::text(), vec![at(700.0)]));
    let delete = Op::from(DeleteField::new("f10.0".parse().unwrap()));
    assert_eq!(
        (
            create.class(),
            delete.class(),
            create.requires_rewrite(),
            delete.requires_rewrite(),
            create.form_right(),
            delete.form_right(),
            create
                .authored_fields()
                .iter()
                .map(|a| a.names.clone())
                .collect::<Vec<_>>(),
            delete
                .authored_fields()
                .iter()
                .map(|a| a.field.is_some())
                .collect::<Vec<_>>(),
            create.judged_by_own_right(),
        ),
        (
            ModificationClass::Document,
            ModificationClass::Document,
            false,
            false,
            Some(FormRight::Add),
            Some(FormRight::Delete),
            vec![vec!["a".to_owned()]],
            vec![true],
            true,
        )
    );
}

#[test]
fn the_frozen_samples_apply() {
    let sample = |name: &str| -> Op { serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap() };
    let mut doc = blank();
    for name in [
        "create-field",
        "create-field-radio",
        "create-field-push-button",
        "create-field-date",
    ] {
        doc.apply_all(Origin::Local, [sample(name)]).unwrap();
    }
    let names: Vec<String> = doc.form().unwrap().fields.iter().map(|f| f.name.clone()).collect();
    let mut nested = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    nested.apply_all(Origin::Local, [sample("delete-field")]).unwrap();
    assert_eq!(
        (names, nested.form().unwrap().field_named("address.geo.lat").is_none()),
        (
            vec![
                "contact.email".to_owned(),
                "country".to_owned(),
                "send".to_owned(),
                "visit.date".to_owned()
            ],
            true
        )
    );
}

#[test]
fn unknown_fields_and_kinds_in_the_wire_form_are_rejected() {
    let bad = [
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "text" }, "widgets": [], "colour": 1 } }"#,
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "dial" }, "widgets": [] } }"#,
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "text", "wrap": true }, "widgets": [] } }"#,
        r#"{ "op": "deleteField", "args": { "field": "f1.0", "force": true } }"#,
    ];
    assert!(bad.iter().all(|json| serde_json::from_str::<Op>(json).is_err()));
}

#[test]
fn the_appearances_draw_the_value_and_the_caption() {
    let mut doc = blank();
    create(
        &mut doc,
        CreateField::new("name", FieldSpec::text(), vec![at(700.0)]).with_value(FieldValue::Text("Ada".into())),
    )
    .unwrap();
    create(
        &mut doc,
        CreateField::new(
            "send",
            FieldSpec::PushButton {
                caption: "Send".into(),
                action: None,
            },
            vec![at(660.0)],
        ),
    )
    .unwrap();
    let (name, send) = (common::drawn(&doc, "name"), common::drawn(&doc, "send"));
    assert!(
        name.contains("(Ada) Tj") && send.contains("(Send) Tj"),
        "{name}\n{send}"
    );
}

#[test]
fn radio_buttons_with_plain_exports_are_named_for_them_and_need_no_opt() {
    let mut doc = blank();
    let op = CreateField::new(
        "size",
        FieldSpec::radio_group(),
        vec![
            square(140.0, 600.0).exporting("small"),
            square(180.0, 600.0).exporting("large"),
        ],
    )
    .with_value(FieldValue::Button(Some("large".into())));
    create(&mut doc, op).unwrap();
    let f = field(&doc, "size");
    assert_eq!(
        (
            f.widgets
                .iter()
                .map(|w| w.on_state.clone().unwrap())
                .collect::<Vec<_>>(),
            f.value,
            entry(&doc, obj(&f.id), "Opt").is_none()
        ),
        (
            vec!["small".to_owned(), "large".to_owned()],
            Some(FieldValue::Button(Some("large".into()))),
            true
        )
    );
}

#[test]
fn a_field_in_a_tagged_file_is_tagged_unless_it_opts_out() {
    let mut doc = open(&fixture("forms/tagged-form.pdf")).with_appearances(AnnotationAppearances);
    create(
        &mut doc,
        CreateField::new("email", FieldSpec::text(), vec![at(650.0)]).with_tooltip("Email"),
    )
    .unwrap();
    let r = obj(&field(&doc, "email").id);
    assert!(entry(&doc, r, "StructParent").is_some());
}

#[test]
fn flags_that_contradict_the_kind_are_refused_before_anything_is_written() {
    use laminapdf_model::FieldFlags as F;
    let mut doc = blank();
    let cases = [
        CreateField::new("a", FieldSpec::text(), vec![at(700.0)]).with_flags(F::RADIO),
        CreateField::new("b", FieldSpec::CheckBox, vec![square(140.0, 600.0)]).with_flags(F::PUSHBUTTON),
        CreateField::new("c", FieldSpec::CheckBox, vec![square(140.0, 600.0)]).with_flags(F::MULTILINE),
        CreateField::new(
            "d",
            FieldSpec::Text {
                max_len: Some(5),
                comb: true,
            },
            vec![at(700.0)],
        )
        .with_flags(F::MULTILINE),
        CreateField::new(
            "e",
            FieldSpec::Text {
                max_len: Some(5),
                comb: true,
            },
            vec![at(700.0)],
        )
        .with_flags(F::PASSWORD),
        CreateField::new("f", FieldSpec::text(), vec![at(700.0)]).with_flags(F::COMB),
    ];
    let codes: Vec<&str> = cases.into_iter().map(|op| error_code(create(&mut doc, op))).collect();
    assert_eq!((codes, doc.overlay().is_empty()), (vec!["invalid-op"; 6], true));
}

#[test]
fn a_radio_group_keeps_its_chosen_button_on_unless_it_allows_turning_it_off() {
    use laminapdf_model::FieldFlags as F;
    let mut doc = blank();
    create(
        &mut doc,
        CreateField::new("a", FieldSpec::radio_group(), vec![square(140.0, 600.0)]),
    )
    .unwrap();
    let toggling = FieldSpec::RadioGroup { toggle_off: true };
    create(&mut doc, CreateField::new("b", toggling, vec![square(140.0, 560.0)])).unwrap();
    assert_eq!(
        [field(&doc, "a"), field(&doc, "b")].map(|f| f.flags.has(F::NO_TOGGLE_TO_OFF) && f.flags.has(F::RADIO)),
        [true, false]
    );
}

#[test]
fn the_widgets_of_a_check_box_share_one_on_state_and_opt_holds_its_export_for_each() {
    let mut doc = blank();
    let op = CreateField::new(
        "agree",
        FieldSpec::CheckBox,
        vec![square(140.0, 600.0).exporting("I agree"), square(140.0, 560.0)],
    )
    .with_value(FieldValue::Button(Some("I agree".into())));
    create(&mut doc, op).unwrap();
    let f = field(&doc, "agree");
    let opt = entry(&doc, obj(&f.id), "Opt").unwrap();
    assert_eq!(
        (
            f.widgets.iter().map(|w| w.on_state.clone()).collect::<Vec<_>>(),
            opt.as_array().map(<[Object]>::len),
            f.widgets.iter().map(|w| w.state.clone()).collect::<Vec<_>>(),
        ),
        (vec![Some("0".to_owned()); 2], Some(2), vec![Some("0".to_owned()); 2])
    );
}

#[test]
fn a_new_field_under_a_parent_overrides_the_parents_inheritable_entries() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    create(&mut doc, CreateField::new("address.zip", FieldSpec::text(), vec![w])).unwrap();
    let (zip, street) = (field(&doc, "address.zip"), field(&doc, "address.street"));
    assert_eq!(
        (zip.quadding, zip.value, street.quadding, street.value),
        (
            0,
            Some(FieldValue::Text(String::new())),
            2,
            Some(FieldValue::Text("inherited".into()))
        )
    );
}

#[test]
fn deleting_a_field_prunes_the_lists_that_name_it_and_reports_the_ones_it_cant() {
    let mut doc = open(&fixture("forms/actions.pdf")).with_appearances(AnnotationAppearances);
    let secret = field(&doc, "secret").id;
    let first = doc
        .apply_all(Origin::Local, [Op::from(DeleteField::new(secret))])
        .unwrap();
    let name = field(&doc, "name").id;
    let second = doc
        .apply_all(Origin::Local, [Op::from(DeleteField::new(name))])
        .unwrap();
    assert_eq!(
        (
            first.names_still_used.len(),
            second
                .names_still_used
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
        ),
        (0, vec!["name", "name"])
    );
}

#[test]
fn a_parents_max_len_is_refused_unless_the_field_has_its_own_and_a_forms_q_is_overridden() {
    let mut doc = open(&fixture("forms/nested-names.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    // `address` has /Q 2 and, as the fixture grows, no /MaxLen: a field under it takes none.
    create(&mut doc, CreateField::new("address.zip", FieldSpec::text(), vec![w])).unwrap();
    assert_eq!(field(&doc, "address.zip").max_len, None);
    let mut capped = open(&fixture("forms/reference-lists.pdf")).with_appearances(AnnotationAppearances);
    let w = WidgetSpec::new(page(), UserSpaceRect::from_corners(50.0, 400.0, 200.0, 420.0));
    let refused = error_code(create(
        &mut capped,
        CreateField::new("capped.new", FieldSpec::text(), vec![w.clone()]),
    ));
    let own = CreateField::new(
        "capped.own",
        FieldSpec::Text {
            max_len: Some(3),
            comb: false,
        },
        vec![w],
    );
    create(&mut capped, own).unwrap();
    assert_eq!((refused, field(&capped, "capped.own").max_len), ("invalid-op", Some(3)));
}

#[test]
fn toggle_off_and_the_no_toggle_flag_cannot_both_be_asked() {
    let mut doc = blank();
    let both = CreateField::new(
        "r",
        FieldSpec::RadioGroup { toggle_off: true },
        vec![square(140.0, 600.0)],
    )
    .with_flags(laminapdf_model::FieldFlags::NO_TOGGLE_TO_OFF);
    let stray = CreateField::new("t", FieldSpec::text(), vec![at(700.0)])
        .with_flags(laminapdf_model::FieldFlags::NO_TOGGLE_TO_OFF);
    assert_eq!(
        (
            error_code(create(&mut doc, both)),
            error_code(create(&mut doc, stray)),
            doc.overlay().is_empty()
        ),
        ("invalid-op", "invalid-op", true)
    );
}

/// The strings of the array `value` (resolved), as text.
fn strings(doc: &Document, value: &Object) -> Vec<String> {
    let array = doc.cos().deref(value).unwrap().into_owned();
    array
        .as_array()
        .unwrap()
        .iter()
        .map(|o| match o {
            Object::String(s) => String::from_utf8_lossy(&s.bytes).into_owned(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn dict_at(doc: &Document, num: u32) -> laminapdf_cos::Dict {
    let reference = Object::Ref(laminapdf_cos::ObjRef::new(num, 0));
    doc.cos().deref(&reference).unwrap().as_dict().unwrap().clone()
}

fn delete(doc: &mut Document, name: &str) -> laminapdf_ops::Applied {
    let id = field(doc, name).id;
    doc.apply_all(Origin::Local, [Op::from(DeleteField::new(id))]).unwrap()
}

#[test]
fn deleting_a_field_prunes_indirect_lists_chains_and_unsigned_locks_and_leaves_a_signed_one() {
    let mut doc = open(&fixture("forms/reference-lists.pdf")).with_appearances(AnnotationAppearances);
    let applied = delete(&mut doc, "a");
    // Object 21 is the first action's indirect list, 22 the chained action (which loops back),
    // 23 the unsigned field's indirect lock, 19 the signed field with its own.
    let first = strings(&doc, &Object::Ref(laminapdf_cos::ObjRef::new(21, 0)));
    let chained = strings(&doc, dict_at(&doc, 22).get("Fields").unwrap());
    let lock = strings(&doc, dict_at(&doc, 23).get("Fields").unwrap());
    let signed_lock = {
        let d = dict_at(&doc, 19);
        let lock = doc.cos().deref(d.get("Lock").unwrap()).unwrap().into_owned();
        strings(&doc, lock.as_dict().unwrap().get("Fields").unwrap())
    };
    let alone = strings(
        &doc,
        dict_at(&doc, 16)
            .get("AA")
            .and_then(|aa| aa.as_dict())
            .unwrap()
            .get("U")
            .and_then(|u| u.as_dict())
            .unwrap()
            .get("Fields")
            .unwrap(),
    );
    let holders: Vec<String> = applied.names_still_used.iter().map(|(_, h)| h.clone()).collect();
    assert_eq!(
        (first, chained, lock, signed_lock, alone, holders),
        (
            vec!["b".to_owned()],
            vec!["b".to_owned()],
            vec!["c".to_owned()],
            vec!["c".to_owned()],
            vec!["a".to_owned()],
            vec!["f16.0".to_owned()]
        )
    );
}

#[test]
fn a_lock_on_a_signed_field_is_left_as_it_is_and_reported() {
    let mut doc = open(&fixture("forms/reference-lists.pdf")).with_appearances(AnnotationAppearances);
    let applied = delete(&mut doc, "c");
    let signed = dict_at(&doc, 19);
    let lock = signed.get("Lock").and_then(|l| l.as_dict()).unwrap();
    let still = strings(&doc, lock.get("Fields").unwrap());
    let holders: Vec<String> = applied.names_still_used.iter().map(|(_, h)| h.clone()).collect();
    // The unsigned lock lost `c`; the signed field's names only it and stays.
    let unsigned = strings(&doc, dict_at(&doc, 23).get("Fields").unwrap());
    assert_eq!(
        (still, holders, unsigned),
        (vec!["c".to_owned()], vec!["f19.0".to_owned()], vec!["a".to_owned()])
    );
}

#[test]
fn a_forms_default_q_does_not_reach_a_field_that_asks_for_left_alignment() {
    let mut doc = open(&fixture("forms/fields.pdf")).with_appearances(AnnotationAppearances);
    let first = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let w = WidgetSpec::new(first, UserSpaceRect::from_corners(50.0, 40.0, 200.0, 60.0));
    create(&mut doc, CreateField::new("extra", FieldSpec::text(), vec![w])).unwrap();
    assert_eq!(field(&doc, "extra").quadding, 0);
}
