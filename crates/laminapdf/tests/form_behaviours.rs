//! Field behaviours, calculation and tab order through the façade (todo E9g): a price, a quantity
//! and a total on `fixtures/forms/blank-page.pdf`, saved into the byte golden `behaviours.pdf` in
//! `fixtures/golden/forms/authoring/`, the same state saved to the same bytes twice, and the
//! saved file read again. `UPDATE_GOLDEN=1` rewrites the golden.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

#[path = "common/golden.rs"]
mod golden;
use laminapdf::{
    CalculateSpec, CreateField, Document, EditWarning, FieldBehaviour, FieldId, FieldSpec, FieldValue, FormatSpec,
    FunctionSpec, Op, OpenOptions, SaveMode, SaveOptions, SetCalculationOrder, SetFieldBehaviour, SetFieldValue,
    SetTabOrder, TabOrderSpec, Tabs, UserSpaceRect, ValidateSpec, Warning, WidgetSpec,
};
use laminapdf_test_fixtures::fixture;

fn open() -> Document {
    Document::open_bytes(fixture("forms/blank-page.pdf"), OpenOptions::new()).unwrap()
}

fn create(name: &str, y: f64) -> Op {
    CreateField::new(
        name,
        FieldSpec::text(),
        vec![WidgetSpec::new(
            "p3.0".parse().unwrap(),
            UserSpaceRect::from_corners(140.0, y, 340.0, y + 20.0),
        )],
    )
    .into()
}

fn money() -> FormatSpec {
    FormatSpec::Number {
        decimals: 2,
        separator: None,
        negative: None,
        currency: Some("$".to_owned()),
        prepend: true,
    }
}

/// A price, a quantity and a total, formatted, validated and calculated, in an order of their own
/// and a custom tab order, with one price and quantity set.
fn made() -> Document {
    let mut doc = open();
    let ids = doc
        .apply(vec![
            create("price", 100.0),
            create("qty", 140.0),
            create("total", 180.0),
        ])
        .unwrap()
        .created_fields;
    let widgets: Vec<_> = doc
        .form()
        .unwrap()
        .fields
        .iter()
        .rev()
        .map(|f| f.widgets[0].id.parse().unwrap())
        .collect();
    doc.apply(vec![
        SetFieldBehaviour::new(ids[0].clone())
            .with_format(Some(money()))
            .with_validate(Some(ValidateSpec::new(Some(0.0), Some(10_000.0))))
            .into(),
        SetFieldBehaviour::new(ids[1].clone())
            .with_format(Some(FormatSpec::Number {
                decimals: 0,
                separator: None,
                negative: None,
                currency: None,
                prepend: false,
            }))
            .into(),
        SetFieldBehaviour::new(ids[2].clone())
            .with_format(Some(money()))
            .with_calculate(Some(CalculateSpec::new(FunctionSpec::Product, ["price", "qty"])))
            .into(),
        SetCalculationOrder::new(vec![ids[2].clone()]).into(),
        SetTabOrder::new("p3.0".parse().unwrap(), TabOrderSpec::Custom { widgets }).into(),
        SetFieldValue::new(ids[0].clone(), FieldValue::Text("19.99".into())).into(),
        SetFieldValue::new(ids[1].clone(), FieldValue::Text("3".into())).into(),
    ])
    .unwrap();
    doc
}

fn saved() -> Vec<u8> {
    made()
        .save(&SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap()
        .bytes
}

#[test]
fn the_behaviours_save_into_their_golden_and_save_the_same_bytes_twice() {
    let bytes = saved();
    golden::check("golden/forms/authoring", "behaviours.pdf", &bytes);
    assert_eq!(bytes, saved());
}

#[test]
fn a_saved_form_reads_back_its_behaviours_total_order_and_tab_order() {
    let doc = Document::open_bytes(saved(), OpenOptions::new()).unwrap();
    let form = doc.form().unwrap();
    let id = |name: &str| -> FieldId { form.fields.iter().find(|f| f.name == name).unwrap().id.parse().unwrap() };
    let total = doc.field_behaviour(&id("total")).unwrap();
    assert!(matches!(total.format, Some(FieldBehaviour::NumberFormat(_))));
    assert_eq!(total.calculate.unwrap().fields, ["price", "qty"]);
    let price = doc.field_behaviour(&id("price")).unwrap();
    assert!(price.validate.is_some() && price.keystroke.is_some());
    // The total was calculated when the price and quantity were set: 19.99 * 3.
    let held = form.fields.iter().find(|f| f.name == "total").unwrap().value.clone();
    assert_eq!(held, Some(FieldValue::Text("59.97".into())));
    assert_eq!(doc.validate(&id("total"), "59.97").unwrap().shown.text, "$59.97");
    let tabs = doc.tab_order(0).unwrap();
    let names: Vec<_> = tabs
        .widgets
        .iter()
        .map(|w| form.fields.iter().find(|f| f.id == w.field).unwrap().name.clone())
        .collect();
    assert_eq!(
        (tabs.tabs, names),
        (
            Some(Tabs::Annotations),
            ["total", "qty", "price"].map(String::from).to_vec()
        )
    );
}

#[test]
fn replacing_a_script_that_is_not_a_helper_call_is_a_warning_and_the_errors_have_their_codes() {
    let mut doc = Document::open_bytes(fixture("forms/scripts.pdf"), OpenOptions::new()).unwrap();
    let custom: FieldId = doc
        .form()
        .unwrap()
        .fields
        .iter()
        .find(|f| f.name == "custom")
        .unwrap()
        .id
        .parse()
        .unwrap();
    let edited = doc
        .apply(vec![SetFieldBehaviour::new(custom).with_format(Some(money())).into()])
        .unwrap();
    let codes: Vec<_> = edited
        .warnings
        .iter()
        .map(|w| match w {
            Warning::Edit(e @ EditWarning::FieldScriptReplaced { .. }) => e.code(),
            _ => "other",
        })
        .collect();
    assert_eq!(codes, ["field-script-replaced"]);

    let mut doc = open();
    let page = "p3.0".parse().unwrap();
    let refused = |doc: &mut Document, op: Op| doc.apply(vec![op]).unwrap_err().code().to_owned();
    assert_eq!(
        [
            refused(&mut doc, SetTabOrder::new(page, TabOrderSpec::Structure).into()),
            refused(
                &mut doc,
                SetTabOrder::new(
                    "p3.0".parse().unwrap(),
                    TabOrderSpec::Custom {
                        widgets: vec!["a99.0".parse().unwrap()]
                    }
                )
                .into()
            ),
        ],
        ["tab-order-needs-structure", "tab-order-invalid"]
    );
}
