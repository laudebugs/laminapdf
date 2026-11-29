//! Creating form fields through the façade (todo E9b): each kind of field on
//! `fixtures/forms/blank-page.pdf` saved into a byte golden in `fixtures/golden/forms/authoring/`,
//! and the same state saved to the same bytes twice. `UPDATE_GOLDEN=1` rewrites the goldens.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests: a panic is a test failure"
)]

use laminapdf::{
    ButtonAction, CreateField, DeleteField, Document, FieldFlags, FieldOption, FieldSpec, FieldValue, Op, OpenOptions,
    SaveMode, SaveOptions, SubmitEncoding, UserSpaceRect, WidgetSpec,
};
use laminapdf_test_fixtures::{fixture, fixtures_dir};

fn blank() -> Document {
    Document::open_bytes(fixture("forms/blank-page.pdf"), OpenOptions::new()).unwrap()
}

fn widget(doc: &Document, y: f64) -> WidgetSpec {
    let page = doc.page_info(0).unwrap().id;
    WidgetSpec::new(page, UserSpaceRect::from_corners(140.0, y, 300.0, y + 20.0))
}

fn countries() -> Vec<FieldOption> {
    vec![
        FieldOption::new("UK").shown_as("United Kingdom"),
        FieldOption::new("FR"),
    ]
}

/// The op that makes the field of `kind`, which the golden of that name holds.
fn field(doc: &Document, kind: &str) -> CreateField {
    let at = widget(doc, 700.0);
    match kind {
        "text" => CreateField::new("name", FieldSpec::text(), vec![at])
            .with_tooltip("Your name")
            .with_value(FieldValue::Text("Ada Lovelace".into())),
        "multiline" => CreateField::new("notes", FieldSpec::text(), vec![at])
            .with_flags(FieldFlags::MULTILINE)
            .with_value(FieldValue::Text("A longer answer\nover two lines".into())),
        "comb" => CreateField::new(
            "code",
            FieldSpec::Text {
                max_len: Some(8),
                comb: true,
            },
            vec![at],
        )
        .with_value(FieldValue::Text("AB12CD34".into())),
        "check-box" => CreateField::new("agree", FieldSpec::CheckBox, vec![at.exporting("Agreed")])
            .with_value(FieldValue::Button(Some("Agreed".into()))),
        "radio-group" => {
            let second = widget(doc, 660.0).exporting("United States");
            CreateField::new("country", FieldSpec::RadioGroup, vec![at.exporting("uk"), second])
                .with_value(FieldValue::Button(Some("uk".into())))
        }
        "combo-box" => CreateField::new(
            "country",
            FieldSpec::ComboBox {
                options: countries(),
                editable: false,
            },
            vec![at],
        )
        .with_value(FieldValue::Choice(vec!["FR".into()])),
        "list-box" => CreateField::new(
            "country",
            FieldSpec::ListBox {
                options: countries(),
                multi_select: true,
            },
            vec![at],
        )
        .with_value(FieldValue::Choice(vec!["UK".into(), "FR".into()])),
        "push-button" => CreateField::new(
            "send",
            FieldSpec::PushButton {
                caption: "Send".into(),
                action: Some(ButtonAction::SubmitForm {
                    url: "https://example.org/form".into(),
                    format: SubmitEncoding::Xfdf,
                    fields: Vec::new(),
                    include: true,
                }),
            },
            vec![at],
        ),
        other => panic!("no kind {other}"),
    }
}

const KINDS: [&str; 8] = [
    "text",
    "multiline",
    "comb",
    "check-box",
    "radio-group",
    "combo-box",
    "list-box",
    "push-button",
];

fn made(kind: &str) -> Vec<u8> {
    let mut doc = blank();
    let op = field(&doc, kind);
    doc.apply(vec![Op::from(op)]).unwrap();
    doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap()
        .bytes
}

/// Compares `bytes` with the golden `name` in `fixtures/golden/forms/authoring/`;
/// `UPDATE_GOLDEN=1` rewrites it.
fn check_golden(name: &str, bytes: &[u8]) {
    let golden = fixtures_dir().join("golden/forms/authoring").join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, bytes).unwrap();
    }
    assert!(
        std::fs::read(&golden).unwrap() == bytes,
        "{} is stale: run with UPDATE_GOLDEN=1",
        golden.display()
    );
}

#[test]
fn every_kind_of_field_saves_into_its_golden() {
    for kind in KINDS {
        check_golden(&format!("{kind}.pdf"), &made(kind));
    }
}

#[test]
fn the_same_creation_saves_the_same_bytes() {
    for kind in KINDS {
        assert_eq!(made(kind), made(kind), "{kind}");
    }
}

#[test]
fn a_created_field_reports_its_id_and_widgets_and_a_delete_takes_it_away() {
    let mut doc = blank();
    let op = field(&doc, "radio-group");
    let edited = doc.apply(vec![Op::from(op)]).unwrap();
    let id = edited.created_fields[0].clone();
    let listed = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "country")
        .unwrap();
    doc.apply(vec![Op::from(DeleteField::new(id.clone()))]).unwrap();
    assert_eq!(
        (
            listed.id,
            edited.created_annotations.len(),
            doc.form().unwrap().fields.len(),
            edited.created_fields.len()
        ),
        (id.to_string(), 2, 0, 1)
    );
}
