//! `SetFieldBehaviour`, `SetCalculationOrder` and `SetTabOrder` (todo E9g, E9 plan §2.3): the
//! `/AA` helper calls written (and read back by E8f's reader), `/CO`, `/Tabs` and `/Annots`, the
//! refusals, what is replaced, undo and redo, and the frozen wire samples.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{claiming, fixture, fixture_text, open, snapshot};
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{
    Behaviour, CalculateFunction, FieldBehaviour, FieldKind, FieldTrigger, FieldValue, NegativeStyle, PageId,
    SeparatorStyle, SpecialFormat, TerminalField, UserSpaceRect,
};
use laminapdf_ops::{
    CalculateSpec, CreateField, Document, FieldSpec, FormatSpec, FunctionSpec, ModificationClass, NegativeSpec, Op,
    OpLog, Origin, SeparatorSpec, SetCalculationOrder, SetFieldBehaviour, SetFieldValue, SetTabOrder, SpecialSpec,
    TabOrderSpec, ValidateSpec, WidgetSpec,
};

fn apply(doc: &mut Document, op: impl Into<Op>) -> laminapdf_ops::Result<laminapdf_ops::Applied> {
    doc.apply_all(Origin::Local, [op.into()])
}

fn code(result: laminapdf_ops::Result<laminapdf_ops::Applied>) -> &'static str {
    result.unwrap_err().code()
}

fn scripts() -> Document {
    open(&fixture("forms/scripts.pdf")).with_appearances(AnnotationAppearances)
}

fn field(doc: &Document, name: &str) -> TerminalField {
    doc.form().unwrap().field_named(name).cloned().unwrap()
}

fn behaviour(doc: &Document, name: &str) -> Behaviour {
    doc.field_behaviour(&field(doc, name)).unwrap()
}

fn dict_at(doc: &Document, r: ObjRef) -> Dict {
    doc.cos().deref(&Object::Ref(r)).unwrap().as_dict().cloned().unwrap()
}

fn field_dict(doc: &Document, name: &str) -> Dict {
    dict_at(doc, field(doc, name).id.as_lamina_id().obj_ref().unwrap())
}

/// The text of the script under `key` in the field's `/AA`.
fn script(doc: &Document, name: &str, key: &str) -> Option<String> {
    let d = field_dict(doc, name);
    let aa = match d.get("AA")? {
        Object::Dict(aa) => aa.clone(),
        Object::Ref(r) => dict_at(doc, *r),
        _ => return None,
    };
    let action = match aa.get(key)? {
        Object::Dict(a) => a.clone(),
        Object::Ref(r) => dict_at(doc, *r),
        _ => return None,
    };
    match action.get("JS")? {
        Object::String(s) => Some(laminapdf_syntax::text::decode_text_string(&s.bytes)),
        _ => None,
    }
}

fn acro(doc: &Document) -> Dict {
    let value = doc.catalog().unwrap().get("AcroForm").cloned().unwrap();
    doc.cos().deref(&value).unwrap().as_dict().unwrap().clone()
}

/// The names of the fields `/CO` lists, in order.
fn calculation_order(doc: &Document) -> Vec<String> {
    let form = doc.form().unwrap();
    match acro(doc).get("CO") {
        Some(Object::Array(items)) => items
            .iter()
            .filter_map(Object::as_ref)
            .filter_map(|r| form.field(&laminapdf_model::FieldId::object(r)).map(|f| f.name.clone()))
            .collect(),
        _ => Vec::new(),
    }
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

#[test]
fn a_number_format_writes_acrobats_format_and_keystroke_calls_and_reads_back() {
    let mut doc = scripts();
    let id = field(&doc, "qty").id;
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(Some(money()))).unwrap();
    assert_eq!(
        (script(&doc, "qty", "F"), script(&doc, "qty", "K")),
        (
            Some(r#"AFNumber_Format(2, 0, 0, 0, "$", true);"#.to_owned()),
            Some(r#"AFNumber_Keystroke(2, 0, 0, 0, "$", true);"#.to_owned())
        )
    );
    let read = behaviour(&doc, "qty");
    assert!(matches!(read.format, Some(FieldBehaviour::NumberFormat(ref n)) if n.decimals == 2 && n.currency == "$"));
    assert_eq!(read.keystroke, read.format);
    // What the field shows: its held value, formatted.
    assert_eq!(read.show("3").text, "$3.00");
}

#[test]
fn every_kind_of_format_is_read_back_as_the_behaviour_asked_for() {
    let cases = [
        (
            FormatSpec::Number {
                decimals: 3,
                separator: Some(SeparatorSpec::DotComma),
                negative: Some(NegativeSpec::RedParentheses),
                currency: Some(" EUR".to_owned()),
                prepend: false,
            },
            "1234.5",
            "1.234,500 EUR".to_owned(),
        ),
        (
            FormatSpec::Percent {
                decimals: 1,
                separator: None,
                prepend: false,
            },
            "0.1234",
            "12.3%".to_owned(),
        ),
        (
            FormatSpec::Date {
                pattern: "mmmm d, yyyy".to_owned(),
            },
            "3/7/2026",
            "March 7, 2026".to_owned(),
        ),
        (
            FormatSpec::Time {
                pattern: "h:MM tt".to_owned(),
            },
            "14:05",
            String::new(),
        ),
        (
            FormatSpec::Special {
                kind: SpecialSpec::Phone,
            },
            "5551234567",
            "(555) 123-4567".to_owned(),
        ),
        (
            FormatSpec::Special { kind: SpecialSpec::Zip },
            "12345",
            "12345".to_owned(),
        ),
    ];
    for (spec, typed, shown) in cases {
        let mut doc = scripts();
        let id = field(&doc, "qty").id;
        apply(&mut doc, SetFieldBehaviour::new(id).with_format(Some(spec.clone()))).unwrap();
        let read = behaviour(&doc, "qty");
        let format = read.format.clone().unwrap();
        let expected = match (&spec, &format) {
            (FormatSpec::Number { .. }, FieldBehaviour::NumberFormat(n)) => {
                n.separator == SeparatorStyle::DotComma && n.negative == NegativeStyle::RedParentheses && !n.prepend
            }
            (FormatSpec::Percent { .. }, FieldBehaviour::PercentFormat(p)) => p.decimals == 1,
            (FormatSpec::Date { .. }, FieldBehaviour::DateFormat(d)) => d.pattern == "mmmm d, yyyy",
            (FormatSpec::Time { .. }, FieldBehaviour::TimeFormat(d)) => d.pattern == "h:MM tt",
            (
                FormatSpec::Special {
                    kind: SpecialSpec::Phone,
                },
                FieldBehaviour::SpecialFormat(k),
            ) => *k == SpecialFormat::Phone,
            (FormatSpec::Special { kind: SpecialSpec::Zip }, FieldBehaviour::SpecialFormat(k)) => {
                *k == SpecialFormat::Zip
            }
            _ => false,
        };
        assert!(expected, "{spec:?} reads back as {format:?}");
        assert!(read.keystroke.is_some(), "{spec:?} has a keystroke call");
        if !shown.is_empty() {
            assert_eq!(read.show(typed).text, shown, "{spec:?}");
        }
    }
}

#[test]
fn a_validation_writes_a_range_with_each_bound_optional() {
    let mut doc = scripts();
    let id = field(&doc, "qty").id;
    apply(
        &mut doc,
        SetFieldBehaviour::new(id.clone()).with_validate(Some(ValidateSpec::new(Some(1.0), Some(10.5)))),
    )
    .unwrap();
    assert_eq!(
        script(&doc, "qty", "V").as_deref(),
        Some("AFRange_Validate(true, 1, true, 10.5);")
    );
    apply(
        &mut doc,
        SetFieldBehaviour::new(id.clone()).with_validate(Some(ValidateSpec::new(None, Some(-2.0)))),
    )
    .unwrap();
    assert_eq!(
        script(&doc, "qty", "V").as_deref(),
        Some("AFRange_Validate(false, 0, true, -2);")
    );
    let read = behaviour(&doc, "qty");
    assert!(matches!(read.validate, Some(FieldBehaviour::RangeValidate(r)) if r.min.is_none() && r.max == Some(-2.0)));
    apply(&mut doc, SetFieldBehaviour::new(id).with_validate(None)).unwrap();
    assert!(script(&doc, "qty", "V").is_none() && behaviour(&doc, "qty").validate.is_none());
}

#[test]
fn a_calculation_is_written_and_joins_the_end_of_the_calculation_order_until_it_is_cleared() {
    let mut doc = scripts();
    let before = calculation_order(&doc);
    assert_eq!(before, ["total", "sum", "added", "doubled", "euros"]);
    let id = field(&doc, "balance").id;
    let calc = CalculateSpec::new(FunctionSpec::Average, ["price", "qty"]);
    apply(&mut doc, SetFieldBehaviour::new(id.clone()).with_calculate(Some(calc))).unwrap();
    assert_eq!(
        script(&doc, "balance", "C").as_deref(),
        Some(r#"AFSimple_Calculate("AVG", new Array ("price", "qty"));"#)
    );
    let mut expected = before.clone();
    expected.push("balance".to_owned());
    assert_eq!(calculation_order(&doc), expected);
    let read = behaviour(&doc, "balance").calculate.unwrap();
    assert_eq!(
        (read.function, read.fields),
        (CalculateFunction::Average, vec!["price".to_owned(), "qty".to_owned()])
    );
    // Setting it again doesn't list the field twice.
    apply(
        &mut doc,
        SetFieldBehaviour::new(id.clone()).with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["qty"]))),
    )
    .unwrap();
    assert_eq!(calculation_order(&doc), expected);
    apply(&mut doc, SetFieldBehaviour::new(id).with_calculate(None)).unwrap();
    assert_eq!(calculation_order(&doc), before);
    assert!(script(&doc, "balance", "C").is_none());
}

#[test]
fn a_calculation_runs_in_the_order_it_was_written() {
    let mut doc = scripts();
    let id = field(&doc, "balance").id;
    apply(
        &mut doc,
        SetFieldBehaviour::new(id).with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["qty"]))),
    )
    .unwrap();
    let qty = field(&doc, "qty").id;
    doc.apply_all(
        Origin::Local,
        [Op::from(SetFieldValue::new(qty, FieldValue::Text("7".to_owned())))],
    )
    .unwrap();
    assert_eq!(field(&doc, "balance").value, Some(FieldValue::Text("7".to_owned())));
}

#[test]
fn a_script_that_is_not_a_helper_call_is_replaced_and_listed() {
    let mut doc = scripts();
    let id = field(&doc, "custom").id;
    assert_eq!(behaviour(&doc, "custom").not_handled, [FieldTrigger::Format]);
    let applied = apply(&mut doc, SetFieldBehaviour::new(id).with_format(Some(money()))).unwrap();
    assert_eq!(applied.scripts_replaced, [("custom".to_owned(), "F".to_owned())]);
    let read = behaviour(&doc, "custom");
    assert!(read.not_handled.is_empty() && read.format.is_some());
    // A trigger the op leaves out keeps its script, handled or not.
    let mut doc = scripts();
    let id = field(&doc, "doubled").id;
    let applied = apply(
        &mut doc,
        SetFieldBehaviour::new(id).with_validate(Some(ValidateSpec::new(Some(0.0), None))),
    )
    .unwrap();
    assert_eq!(applied.scripts_replaced.len(), 0);
    assert_eq!(behaviour(&doc, "doubled").not_handled, [FieldTrigger::Calculate]);
}

#[test]
fn clearing_a_format_removes_its_helper_calls_and_keeps_the_validation() {
    let mut doc = scripts();
    let id = field(&doc, "price").id;
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(None)).unwrap();
    let read = behaviour(&doc, "price");
    assert!(read.format.is_none() && read.keystroke.is_none());
    assert!(read.validate.is_some(), "the validation stays");
    assert!(script(&doc, "price", "F").is_none() && script(&doc, "price", "K").is_none());
}

#[test]
fn a_kid_widgets_own_script_would_shadow_the_field_so_it_is_taken_off() {
    let mut doc = scripts();
    let kid = field(&doc, "kid");
    assert!(behaviour(&doc, "kid").format.is_some(), "the widget holds the format");
    let widget = kid.widgets[0].id.as_lamina_id().obj_ref().unwrap();
    apply(
        &mut doc,
        SetFieldBehaviour::new(kid.id).with_format(Some(FormatSpec::Special { kind: SpecialSpec::Ssn })),
    )
    .unwrap();
    let read = behaviour(&doc, "kid");
    assert!(matches!(
        read.format,
        Some(FieldBehaviour::SpecialFormat(SpecialFormat::Ssn))
    ));
    assert!(
        dict_at(&doc, widget).get("AA").is_none(),
        "the widget's own /AA is gone"
    );
}

#[test]
fn what_a_field_cannot_have_is_refused_before_anything_is_written() {
    let mut doc = scripts();
    let before = snapshot(&doc);
    let price = field(&doc, "price").id;
    let go = field(&doc, "go").id;
    let calc = |fields: &[&str]| Some(CalculateSpec::new(FunctionSpec::Sum, fields.iter().copied()));
    let results = [
        // a push button has no format
        code(apply(&mut doc, SetFieldBehaviour::new(go).with_format(Some(money())))),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new("f999.0".parse().unwrap()).with_format(None),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_calculate(calc(&[])),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_calculate(calc(&["price"])),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_calculate(calc(&["a..b"])),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_validate(Some(ValidateSpec::new(Some(2.0), Some(1.0)))),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_validate(Some(ValidateSpec::new(Some(f64::NAN), None))),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price.clone()).with_format(Some(FormatSpec::Percent {
                decimals: 21,
                separator: None,
                prepend: false,
            })),
        )),
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(price).with_format(Some(FormatSpec::Date { pattern: String::new() })),
        )),
    ];
    assert_eq!(
        results,
        [
            "invalid-op",
            "unknown-field",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op"
        ]
    );
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn a_signature_field_has_no_behaviour() {
    let mut doc = open(&fixture("signed/signature-field-locked.pdf")).with_appearances(AnnotationAppearances);
    let sig = doc
        .form()
        .unwrap()
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Signature)
        .unwrap()
        .id
        .clone();
    assert_eq!(
        code(apply(&mut doc, SetFieldBehaviour::new(sig).with_format(None))),
        "field-is-signature"
    );
}

#[test]
fn a_file_that_claims_pdfa_takes_no_helper_script_but_can_clear_one() {
    let mut doc = open(&fixture("forms/pdfa-form.pdf")).with_appearances(AnnotationAppearances);
    let id = doc.form().unwrap().fields[0].id.clone();
    let before = snapshot(&doc);
    assert_eq!(
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(id.clone()).with_format(Some(money()))
        )),
        "pdfa-field-actions"
    );
    assert_eq!(snapshot(&doc), before);
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(None)).unwrap();
}

#[test]
fn a_helper_a_field_above_holds_cannot_be_cleared_from_below() {
    let mut doc = open(&inherited());
    let id = doc.form().unwrap().field_named("g.leaf").unwrap().id.clone();
    assert!(matches!(
        behaviour(&doc, "g.leaf").format,
        Some(FieldBehaviour::PercentFormat(_))
    ));
    let before = snapshot(&doc);
    assert_eq!(
        code(apply(&mut doc, SetFieldBehaviour::new(id.clone()).with_format(None))),
        "invalid-op"
    );
    assert_eq!(snapshot(&doc), before);
    // Setting its own shadows the parent's.
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(Some(money()))).unwrap();
    assert!(matches!(
        behaviour(&doc, "g.leaf").format,
        Some(FieldBehaviour::NumberFormat(_))
    ));
}

/// A text field `t` with two kid widgets: the first holds a helper format and a keystroke
/// script that isn't a helper call, the second a validation script that isn't one.
fn two_widgets() -> Vec<u8> {
    common::classic(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [6 0 R 7 0 R] >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            b"<< /Fields [8 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 4 0 R >> >> >>",
            b"<< /Parent 8 0 R /Subtype /Widget /Rect [10 10 100 30] /P 3 0 R /AA << /F << /S /JavaScript /JS (AFPercent_Format\\(1, 0\\);) >> /K << /S /JavaScript /JS (event.rc = true;) >> >> >>",
            b"<< /Parent 8 0 R /Subtype /Widget /Rect [10 40 100 60] /P 3 0 R /AA << /V << /S /JavaScript /JS (event.rc = false;) >> >> >>",
            b"<< /FT /Tx /T (t) /Kids [6 0 R 7 0 R] >>",
        ],
        "<< /Size 9 /Root 1 0 R >>",
    )
}

fn widget_triggers(doc: &Document, widget: u32) -> Vec<(FieldTrigger, bool)> {
    doc.own_triggers(ObjRef::new(widget, 0)).unwrap()
}

#[test]
fn a_kid_widgets_script_that_is_not_a_helper_call_survives_a_clear_and_goes_when_the_op_sets_it() {
    let mut doc = open(&two_widgets());
    let id = field(&doc, "t").id;
    // Clearing the format takes its helper off the widget and leaves the other script, unreported.
    let applied = apply(&mut doc, SetFieldBehaviour::new(id.clone()).with_format(None)).unwrap();
    assert_eq!(
        (widget_triggers(&doc, 6), applied.scripts_replaced.len()),
        (vec![(FieldTrigger::Keystroke, false)], 0)
    );
    // Setting a format replaces that script and the widget's, and a validation on the second
    // widget: each is reported once, whichever widget holds it.
    let applied = apply(
        &mut doc,
        SetFieldBehaviour::new(id)
            .with_format(Some(money()))
            .with_validate(Some(ValidateSpec::new(Some(0.0), None))),
    )
    .unwrap();
    let mut replaced = applied.scripts_replaced;
    replaced.sort();
    assert_eq!(
        (replaced, widget_triggers(&doc, 6), widget_triggers(&doc, 7)),
        (
            vec![("t".to_owned(), "K".to_owned()), ("t".to_owned(), "V".to_owned())],
            Vec::new(),
            Vec::new()
        )
    );
    let read = behaviour(&doc, "t");
    assert!(read.format.is_some() && read.validate.is_some() && read.not_handled.is_empty());
}

#[test]
fn clearing_a_validation_removes_a_script_on_any_widget_and_reports_it() {
    let mut doc = open(&two_widgets());
    let id = field(&doc, "t").id;
    let applied = apply(&mut doc, SetFieldBehaviour::new(id).with_validate(None)).unwrap();
    assert_eq!(applied.scripts_replaced, [("t".to_owned(), "V".to_owned())]);
    assert_eq!(widget_triggers(&doc, 7), Vec::new());
}

/// A leaf `g.leaf` holding its own percent format, under a group `g` whose `/AA /K` is `script`.
fn leaf_under_keystroke(script: &str) -> Document {
    let group = format!("<< /T (g) /Kids [6 0 R] /AA << /K << /S /JavaScript /JS ({script}) >> >> >>");
    open(&common::classic(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [6 0 R] >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            b"<< /Fields [7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 4 0 R >> >> >>",
            b"<< /FT /Tx /T (leaf) /Parent 7 0 R /Subtype /Widget /Rect [10 10 100 30] /P 3 0 R /AA << /F << /S /JavaScript /JS (AFPercent_Format\\(1, 0\\);) >> >> >>",
            group.as_bytes(),
        ],
        "<< /Size 8 /Root 1 0 R >>",
    ))
}

#[test]
fn a_keystroke_helper_a_field_above_holds_cannot_be_cleared_with_the_format_either() {
    // The leaf holds its own format; only the group's keystroke is inherited.
    let mut doc = leaf_under_keystroke("AFPercent_Keystroke\\(1, 0\\);");
    let id = doc.form().unwrap().field_named("g.leaf").unwrap().id.clone();
    let before = snapshot(&doc);
    assert_eq!(
        code(apply(&mut doc, SetFieldBehaviour::new(id).with_format(None))),
        "invalid-op"
    );
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn a_keystroke_script_a_field_above_holds_that_is_no_helper_call_does_not_stop_a_clear() {
    // Nothing runs that script and the clear leaves it alone, so it is no reason to refuse.
    let mut doc = leaf_under_keystroke("event.rc = true;");
    let id = doc.form().unwrap().field_named("g.leaf").unwrap().id.clone();
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(None)).unwrap();
    assert_eq!(behaviour(&doc, "g.leaf").format, None);
    assert_eq!(behaviour(&doc, "g.leaf").not_handled, [FieldTrigger::Keystroke]);
}

#[test]
fn a_calculation_cannot_read_its_own_field_a_field_above_it_or_a_field_the_form_lacks() {
    let mut doc = open(&inherited());
    let id = doc.form().unwrap().field_named("g.leaf").unwrap().id.clone();
    let before = snapshot(&doc);
    let results = ["g.leaf", "g", "nothing", "g.other"].map(|name| {
        code(apply(
            &mut doc,
            SetFieldBehaviour::new(id.clone()).with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, [name]))),
        ))
    });
    assert_eq!(results, ["invalid-op"; 4]);
    assert_eq!(snapshot(&doc), before);
}

/// A group `g` whose `/AA /F` is a percent format, and a leaf `g.leaf` that has none of its own.
fn inherited() -> Vec<u8> {
    common::classic(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [6 0 R] >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            b"<< /Fields [7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 4 0 R >> >> >>",
            b"<< /FT /Tx /T (leaf) /Parent 7 0 R /Subtype /Widget /Rect [10 10 100 30] /P 3 0 R >>",
            b"<< /T (g) /Kids [6 0 R] /AA << /F << /S /JavaScript /JS (AFPercent_Format\\(1, 0\\);) >> >> >>",
        ],
        "<< /Size 8 /Root 1 0 R >>",
    )
}

#[test]
fn a_format_redraws_the_widgets_that_hold_a_value() {
    let mut doc = scripts();
    let id = field(&doc, "qty").id;
    apply(&mut doc, SetFieldBehaviour::new(id).with_format(Some(money()))).unwrap();
    let text = common::drawn(&doc, "qty");
    assert!(text.contains("$3.00"), "{text}");
}

#[test]
fn apply_then_undo_leaves_the_overlay_empty_and_redo_makes_the_same_bytes() {
    let mut doc = scripts();
    let before = snapshot(&doc);
    let (qty, balance) = (field(&doc, "qty").id, field(&doc, "balance").id);
    apply(&mut doc, SetFieldBehaviour::new(qty.clone()).with_format(Some(money()))).unwrap();
    let formatted = snapshot(&doc);
    apply(
        &mut doc,
        SetFieldBehaviour::new(balance).with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["qty"]))),
    )
    .unwrap();
    let calculated = snapshot(&doc);
    apply(
        &mut doc,
        SetFieldBehaviour::new(qty).with_format(None).with_validate(None),
    )
    .unwrap();
    let cleared = snapshot(&doc);
    for expected in [&calculated, &formatted, &before] {
        doc.undo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
    for expected in [&formatted, &calculated, &cleared] {
        doc.redo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
}

#[test]
fn the_calculation_order_takes_exactly_the_calculated_fields_in_any_order() {
    let mut doc = scripts();
    let ids: Vec<_> = ["euros", "doubled", "added", "sum", "total"]
        .iter()
        .map(|n| field(&doc, n).id)
        .collect();
    apply(&mut doc, SetCalculationOrder::new(ids.clone())).unwrap();
    assert_eq!(calculation_order(&doc), ["euros", "doubled", "added", "sum", "total"]);
    let mut rotated = ids.clone();
    rotated.rotate_left(2);
    apply(&mut doc, SetCalculationOrder::new(rotated)).unwrap();
    assert_eq!(calculation_order(&doc), ["added", "sum", "total", "euros", "doubled"]);
    let before = snapshot(&doc);
    let missing = ids[1..].to_vec();
    let mut twice = ids.clone();
    twice.push(ids[0].clone());
    let mut extra = ids.clone();
    extra.push(field(&doc, "qty").id);
    let mut unknown = ids;
    unknown.push("f999.0".parse().unwrap());
    let results =
        [missing, twice, extra, unknown].map(|fields| code(apply(&mut doc, SetCalculationOrder::new(fields))));
    assert_eq!(results, ["invalid-op", "invalid-op", "invalid-op", "unknown-field"]);
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn the_calculation_order_reads_back_as_set_and_lists_a_field_co_misses_last() {
    let mut doc = scripts();
    let names = |doc: &Document| -> Vec<String> {
        let form = doc.form().unwrap();
        doc.calculation_order()
            .unwrap()
            .iter()
            .map(|id| form.field(id).unwrap().name.clone())
            .collect()
    };
    let read = names(&doc);
    let listed = calculation_order(&doc);
    let mut expected = listed.clone();
    expected.extend(read.iter().filter(|n| !listed.contains(n)).cloned());
    assert_eq!(
        read, expected,
        "/CO's order first, then the calculated fields it misses"
    );
    let mut rotated: Vec<_> = read.iter().map(|n| field(&doc, n).id).collect();
    rotated.rotate_left(1);
    apply(&mut doc, SetCalculationOrder::new(rotated.clone())).unwrap();
    assert_eq!(doc.calculation_order().unwrap(), rotated);
    // A new calculation joins the end, as the op appends it to /CO.
    let qty = field(&doc, "qty").id;
    apply(
        &mut doc,
        SetFieldBehaviour::new(qty.clone()).with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["euros"]))),
    )
    .unwrap();
    assert_eq!(doc.calculation_order().unwrap().last(), Some(&qty));
}

#[test]
fn a_form_without_calculations_takes_an_empty_order_and_loses_its_entry() {
    let mut doc = scripts();
    let calculated: Vec<_> = calculation_order(&doc).iter().map(|n| field(&doc, n).id).collect();
    for id in calculated {
        apply(&mut doc, SetFieldBehaviour::new(id).with_calculate(None)).unwrap();
    }
    assert!(
        acro(&doc).get("CO").is_none(),
        "clearing the last calculation removes /CO"
    );
    let before = snapshot(&doc);
    apply(&mut doc, SetCalculationOrder::new(Vec::new())).unwrap();
    assert_eq!(snapshot(&doc), before, "nothing to change");
}

#[test]
fn the_calculation_order_undoes_and_redoes_byte_for_byte() {
    let mut doc = scripts();
    let before = snapshot(&doc);
    let mut ids: Vec<_> = calculation_order(&doc).iter().map(|n| field(&doc, n).id).collect();
    ids.reverse();
    apply(&mut doc, SetCalculationOrder::new(ids)).unwrap();
    let after = snapshot(&doc);
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), before);
    doc.redo().unwrap();
    assert_eq!(snapshot(&doc), after);
}

fn tabs() -> Document {
    open(&fixture("forms/tabs.pdf"))
}

fn pages(doc: &Document) -> Vec<PageId> {
    common::page_ids(doc)
}

fn tabs_entry(doc: &Document, page: &PageId) -> Option<String> {
    let d = dict_at(doc, page.as_lamina_id().obj_ref().unwrap());
    d.get_name("Tabs").map(|n| String::from_utf8_lossy(n).into_owned())
}

fn annots(doc: &Document, page: &PageId) -> Vec<u32> {
    let d = dict_at(doc, page.as_lamina_id().obj_ref().unwrap());
    match doc.cos().deref(d.get("Annots").unwrap()).unwrap().as_array() {
        Some(items) => items.iter().filter_map(Object::as_ref).map(|r| r.num).collect(),
        None => Vec::new(),
    }
}

#[test]
fn rows_columns_and_structure_set_the_pages_tabs_and_leave_the_annotations_alone() {
    let mut doc = tabs();
    let page = pages(&doc)[5].clone();
    assert_eq!(tabs_entry(&doc, &page), None);
    let order = annots(&doc, &page);
    for (spec, expected) in [
        (TabOrderSpec::Rows, "R"),
        (TabOrderSpec::Columns, "C"),
        (TabOrderSpec::Structure, "S"),
    ] {
        apply(&mut doc, SetTabOrder::new(page.clone(), spec)).unwrap();
        assert_eq!(tabs_entry(&doc, &page).as_deref(), Some(expected));
        assert_eq!(annots(&doc, &page), order);
    }
}

#[test]
fn structure_order_needs_a_tagged_file() {
    let mut doc = claiming("");
    let page = pages(&doc)[0].clone();
    let before = snapshot(&doc);
    assert_eq!(
        code(apply(&mut doc, SetTabOrder::new(page, TabOrderSpec::Structure))),
        "tab-order-needs-structure"
    );
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn a_custom_order_moves_the_widgets_in_annots_and_sets_tabs_a_keeping_other_annotations() {
    // Four widgets and a link between the second and third.
    let mut doc = open(&common::classic(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /AcroForm 10 0 R /Version /2.0 >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R 5 0 R 9 0 R 6 0 R 7 0 R] /Tabs /R >>",
            b"<< /FT /Tx /T (a) /Subtype /Widget /Rect [10 10 50 30] /P 3 0 R >>",
            b"<< /FT /Tx /T (b) /Subtype /Widget /Rect [60 10 100 30] /P 3 0 R >>",
            b"<< /FT /Tx /T (c) /Subtype /Widget /Rect [110 10 150 30] /P 3 0 R >>",
            b"<< /FT /Tx /T (d) /Subtype /Widget /Rect [160 10 200 30] /P 3 0 R >>",
            b"<< >>",
            b"<< /Type /Annot /Subtype /Link /Rect [0 0 5 5] /P 3 0 R >>",
            b"<< /Fields [4 0 R 5 0 R 6 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) >>",
        ],
        "<< /Size 11 /Root 1 0 R >>",
    ));
    let page = pages(&doc)[0].clone();
    let widget = |n: u32| -> laminapdf_model::AnnotId { format!("a{n}.0").parse().unwrap() };
    apply(
        &mut doc,
        SetTabOrder::new(
            page.clone(),
            TabOrderSpec::Custom {
                widgets: vec![widget(7), widget(4), widget(6), widget(5)],
            },
        ),
    )
    .unwrap();
    // The link (9) stays third; the four places the widgets held are filled in the new order.
    assert_eq!(annots(&doc, &page), [7, 4, 9, 6, 5]);
    assert_eq!(tabs_entry(&doc, &page).as_deref(), Some("A"));
    let order = doc.tab_order(&page).unwrap();
    assert_eq!(
        order.widgets.iter().map(|w| w.widget.num).collect::<Vec<_>>(),
        [7, 4, 6, 5],
        "the reader follows /Annots under /Tabs /A"
    );
    // A list that misses a widget, repeats one, or names another page's, or a link, is refused.
    let before = snapshot(&doc);
    let bad = [
        vec![widget(7), widget(4), widget(6)],
        vec![widget(7), widget(4), widget(6), widget(6)],
        vec![widget(7), widget(4), widget(6), widget(5), widget(5)],
        vec![widget(7), widget(4), widget(6), widget(9)],
        vec![widget(7), widget(4), widget(6), widget(99)],
        Vec::new(),
    ];
    for widgets in bad {
        assert_eq!(
            code(apply(
                &mut doc,
                SetTabOrder::new(page.clone(), TabOrderSpec::Custom { widgets })
            )),
            "tab-order-invalid"
        );
    }
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn a_file_that_claims_pdf_ua_takes_only_structure_order() {
    let mut doc = open(&fixture("forms/tagged-form.pdf"));
    let page = pages(&doc)[0].clone();
    let widget = doc.page_widgets(&page).unwrap()[0].widget;
    let before = snapshot(&doc);
    let custom = TabOrderSpec::Custom {
        widgets: vec![format!("a{}.0", widget.num).parse().unwrap()],
    };
    let codes = [TabOrderSpec::Rows, TabOrderSpec::Columns, custom]
        .map(|spec| code(apply(&mut doc, SetTabOrder::new(page.clone(), spec))));
    assert_eq!(codes, ["tab-order-needs-structure"; 3]);
    assert_eq!(snapshot(&doc), before);
    apply(&mut doc, SetTabOrder::new(page, TabOrderSpec::Structure)).unwrap();
}

#[test]
fn an_unknown_page_is_refused() {
    let mut doc = tabs();
    assert_eq!(
        code(apply(
            &mut doc,
            SetTabOrder::new("p999.0".parse().unwrap(), TabOrderSpec::Rows)
        )),
        "unknown-page"
    );
}

#[test]
fn tab_order_undoes_and_redoes_byte_for_byte() {
    let mut doc = tabs();
    let page = pages(&doc)[0].clone();
    let before = snapshot(&doc);
    let mut widgets: Vec<laminapdf_model::AnnotId> = doc
        .page_widgets(&page)
        .unwrap()
        .iter()
        .map(|w| format!("a{}.0", w.widget.num).parse().unwrap())
        .collect();
    widgets.reverse();
    apply(
        &mut doc,
        SetTabOrder::new(page.clone(), TabOrderSpec::Custom { widgets }),
    )
    .unwrap();
    let custom = snapshot(&doc);
    apply(&mut doc, SetTabOrder::new(page, TabOrderSpec::Columns)).unwrap();
    let columns = snapshot(&doc);
    for expected in [&custom, &before] {
        doc.undo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
    for expected in [&custom, &columns] {
        doc.redo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
}

#[test]
fn the_ops_are_class_document_and_need_no_rewrite() {
    let mut doc = scripts();
    let id = field(&doc, "qty").id;
    let page = pages(&doc)[0].clone();
    let calculated: Vec<_> = calculation_order(&doc).iter().map(|n| field(&doc, n).id).collect();
    let ops: [Op; 3] = [
        SetFieldBehaviour::new(id).with_format(None).into(),
        SetCalculationOrder::new(calculated).into(),
        SetTabOrder::new(page, TabOrderSpec::Rows).into(),
    ];
    for op in &ops {
        assert_eq!(
            (op.class(), op.requires_rewrite()),
            (ModificationClass::Document, false)
        );
    }
    let named: Vec<_> = ops.iter().map(|op| op.authored_fields().len()).collect();
    assert_eq!(named, [1, 0, 0], "only the behaviour names a field, as E9 plan §5 says");
    doc.apply_all(Origin::Local, ops).unwrap();
}

#[test]
fn a_created_field_takes_a_behaviour_and_a_total_in_one_transaction() {
    let mut doc = open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances);
    let page: PageId = "p3.0".parse().unwrap();
    let widget = |y: f64| WidgetSpec::new(page.clone(), UserSpaceRect::from_corners(100.0, y, 200.0, y + 20.0));
    let applied = doc
        .apply_all(
            Origin::Local,
            [
                CreateField::new("a", FieldSpec::text(), vec![widget(100.0)]).into(),
                CreateField::new("b", FieldSpec::text(), vec![widget(140.0)]).into(),
                CreateField::new("total", FieldSpec::text(), vec![widget(180.0)]).into(),
            ],
        )
        .unwrap();
    let ids = applied.created_fields;
    doc.apply_all(
        Origin::Local,
        [
            SetFieldBehaviour::new(ids[0].clone()).with_format(Some(money())).into(),
            SetFieldBehaviour::new(ids[1].clone()).with_format(Some(money())).into(),
            SetFieldBehaviour::new(ids[2].clone())
                .with_format(Some(money()))
                .with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["a", "b"])))
                .into(),
            SetFieldValue::new(ids[0].clone(), FieldValue::Text("1.5".to_owned())).into(),
            SetFieldValue::new(ids[1].clone(), FieldValue::Text("2.25".to_owned())).into(),
        ],
    )
    .unwrap();
    assert_eq!(field(&doc, "total").value, Some(FieldValue::Text("3.75".to_owned())));
    assert_eq!(calculation_order(&doc), ["total"]);
    assert_eq!(behaviour(&doc, "total").show("3.75").text, "$3.75");
}

#[test]
fn the_frozen_samples_apply_and_unknown_entries_and_variants_are_rejected() {
    let sample = |name: &str| -> Op { serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap() };
    let mut doc = scripts();
    let mut op = sample("set-field-behaviour");
    if let Op::SetFieldBehaviour(b) = &mut op {
        b.field = field(&doc, "balance").id;
    }
    doc.apply_all(Origin::Local, [op]).unwrap();
    let read = behaviour(&doc, "balance");
    assert!(read.format.is_some() && read.validate.is_some() && read.calculate.is_some());
    let mut order = sample("set-calculation-order");
    if let Op::SetCalculationOrder(o) = &mut order {
        o.fields = ["balance", "total", "sum", "added", "doubled", "euros"]
            .iter()
            .map(|n| field(&doc, n).id)
            .collect();
    }
    doc.apply_all(Origin::Local, [order]).unwrap();
    assert_eq!(calculation_order(&doc)[0], "balance");
    let mut tabs_doc = tabs();
    let page = pages(&tabs_doc)[0].clone();
    let mut tab = sample("set-tab-order");
    if let Op::SetTabOrder(t) = &mut tab {
        let widgets: Vec<laminapdf_model::AnnotId> = tabs_doc
            .page_widgets(&page)
            .unwrap()
            .iter()
            .rev()
            .map(|w| format!("a{}.0", w.widget.num).parse().unwrap())
            .collect();
        t.page = page;
        t.order = TabOrderSpec::Custom { widgets };
    }
    tabs_doc.apply_all(Origin::Local, [tab]).unwrap();
    for json in [
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "colour": 1 } }"#,
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "format": { "type": "script", "code": "x" } } }"#,
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "format": { "type": "number", "decimals": 2, "js": "x" } } }"#,
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "format": { "type": "special", "kind": "iban" } } }"#,
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "calculate": { "function": "median", "fields": ["a"] } } }"#,
        r#"{ "op": "setFieldBehaviour", "args": { "field": "f1.0", "validate": { "min": 1, "step": 2 } } }"#,
        r#"{ "op": "setCalculationOrder", "args": { "fields": ["f1.0"], "extra": true } }"#,
        r#"{ "op": "setTabOrder", "args": { "page": "p3.0", "order": { "type": "diagonal" } } }"#,
        r#"{ "op": "setTabOrder", "args": { "page": "p3.0", "order": { "type": "custom" } } }"#,
    ] {
        assert!(serde_json::from_str::<Op>(json).is_err(), "{json}");
    }
}

/// The envelope seed of the `ops_json` fuzz target that runs the behaviour ops to success, on
/// `blank-page.pdf`.
#[test]
fn the_behaviour_log_applies_to_the_blank_page_as_one_step() {
    let log = OpLog::from_json(&fixture_text("ops/v1/behaviour-log.json")).unwrap();
    let mut doc = open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances);
    doc.apply_all(Origin::Local, log.into_ops()).unwrap();
    assert_eq!(calculation_order(&doc), ["total"]);
    assert!(behaviour(&doc, "total").calculate.is_some());
    let page = pages(&doc)[0].clone();
    assert_eq!(tabs_entry(&doc, &page).as_deref(), Some("C"));
}

#[test]
fn a_custom_order_in_a_file_below_pdf_2_takes_off_tabs_and_keeps_the_annots_order() {
    let mut doc = open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances);
    assert_eq!(doc.version().unwrap().as_deref(), Some("1.7"));
    let page = pages(&doc)[0].clone();
    let rect = |y: f64| WidgetSpec::new(page.clone(), UserSpaceRect::from_corners(100.0, y, 200.0, y + 20.0));
    let made = doc
        .apply_all(
            Origin::Local,
            [
                CreateField::new("a", FieldSpec::text(), vec![rect(100.0)]).into(),
                CreateField::new("b", FieldSpec::text(), vec![rect(140.0)]).into(),
            ],
        )
        .unwrap();
    apply(&mut doc, SetTabOrder::new(page.clone(), TabOrderSpec::Columns)).unwrap();
    assert_eq!(tabs_entry(&doc, &page).as_deref(), Some("C"));
    let widgets: Vec<_> = made.created_annotations.iter().rev().cloned().collect();
    apply(
        &mut doc,
        SetTabOrder::new(page.clone(), TabOrderSpec::Custom { widgets }),
    )
    .unwrap();
    let order = doc.tab_order(&page).unwrap();
    assert_eq!(
        (
            tabs_entry(&doc, &page),
            order.tabs,
            order.widgets.iter().map(|w| w.widget).collect::<Vec<_>>()
        ),
        (
            None,
            None,
            made.created_annotations
                .iter()
                .rev()
                .filter_map(|a| a.as_lamina_id().obj_ref())
                .collect::<Vec<_>>()
        )
    );
}
