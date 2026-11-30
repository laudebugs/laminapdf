//! The form cases of the round-trip suite (todo E8c, E.06): `fixtures/forms/fields.pdf` with five
//! fields filled (text, a check box turned off, a radio group, a combo box, and a read-only text
//! field), saved incrementally and as a full rewrite. Lamina reopens each with those values and
//! the fields' required and read-only flags; the tools read the same from the widgets
//! (`fields`: `[name, value, read-only, required]`, sorted by name).
//!
//! Then `fixtures/forms/scripts.pdf`, whose fields format, validate and calculate (todo E8f,
//! E.05, E.07, E.08, E.10): a quantity changed, which recalculates two totals, a date filled and
//! a field hidden. Lamina reopens each save with those values, the totals, the Hidden flag and
//! every field's helper calls still read; the tools read the values.
//!
//! Then form data (todo E8g, E.11, E.12, E.13): `fields.pdf` filled from
//! `fixtures/forms/data/unknown-names.xfdf`, whose unknown names are left out, and `country`
//! reset, each one transaction. Lamina reopens each save with those values; the tools read them.
//!
//! Then a flattened form (todo E8p, E.14): `fields.pdf` with the five fields filled, then
//! flattened for printing. Lamina reopens each save without them, the fields left as they were
//! and the page drawing each flattened widget; the tools find none of the five (`flattened`) and
//! read the fields left.
//!
//! Then authored forms (todo E9b, E.01-E.04): `forms/blank-page.pdf` given a text field, a
//! multi-line one, a combo box and a check box with values, each created in one transaction.
//! Lamina reopens each save with the fields, their kinds and values; the tools read the same.
//!
//! Then signature fields (todo E9f, E.15): `forms/blank-page.pdf` given a visible signature field
//! with a lock and seed values and an invisible one, in one transaction. Lamina reopens each save
//! with the fields unsigned and the lock, the seed values and `/SigFlags` as written; the tools
//! check the pages and the file's other facts, since none of them reads a signature field's lock.
//!
//! Then signed documents (todo E10d, F.03, F.11): `forms/blank-page.pdf` signed twice, first
//! into a new visible signature field and then into a new invisible one, each with a throwaway
//! key and the two-phase flow. Lamina reopens the file with both fields signed, `/SigFlags` 3 and
//! the pages as they were; the tools check the pages and the file's other facts, and open the
//! signed file. The signatures themselves are validated by `laminapdf-sign`'s tests, whose files
//! pyHanko, `pdfsig` and `qpdf --check` read (`fixtures/signed/check_signed.py`, in the full
//! lane's `suites` job); nothing here reads them.
//!
//! Then certified documents (todo E10f, F.05, F.08, F.09): `forms/invoice.pdf` certified at each
//! level into a new invisible signature field, the second also locking the field `number`.
//! Lamina reopens each save and reads the certification and the lock back; the planner's verdict
//! on a change of each class matches ISO 32000-2 §12.8.2.2 (Table 257), and a certified file with
//! a form field filled in, as its level allows, is saved incrementally and reopened with the
//! certification, the lock and the value. The tools check the pages and the file's other facts.
//! The signatures themselves are validated by `fixtures/signed/check_signed.py`.
//!
//! Then behaviours (todo E9g, E.07-E.09): `forms/blank-page.pdf` given a price, a quantity and a
//! total, the price formatted and validated, the total formatted and calculated, then the
//! calculation order and a custom tab order set, in one transaction. Lamina reopens each save with
//! the helper calls read back as written, `/CO` and the tab order; the tools check the pages and
//! the file's other facts, since none of them runs Lamina PDF's helpers (pdf.js's displayed values
//! are compared on `forms/scripts.pdf`, `tools/differential/forms.mjs`).
//!
//! Then configured fields (todo E9e, E.01-E.04): `fields.pdf` with a field renamed under a new
//! parent and given an option, a tooltip and a required flag set on a text field and a check box, a
//! push button's caption changed, a widget moved, a text field shown a second time and a radio
//! option added to one group and removed from another, in one transaction. Lamina reopens each
//! save with the names, the widgets and the values; the tools read the same values.
#![allow(
    unreachable_pub,
    reason = "shared by the tests and the `roundtrip` example, as `tests/common` helpers are"
)]
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test support: a panic is a test failure"
)]

use std::path::Path;

use laminapdf_cos::OpenOptions;
use laminapdf_model::FieldValue;
use laminapdf_ops::{Document, FlattenForm, FlattenIntent, Op, Origin, SetFieldValue};
use laminapdf_save::{Save as _, SaveMode, SaveOptions};
use serde_json::{Value, json};

use super::roundtrip::{Suite, facts};

/// The fields the cases fill, and the value each is given.
fn answers() -> [(&'static str, FieldValue); 5] {
    [
        ("name", FieldValue::Text("Grace Hopper".into())),
        ("agree", FieldValue::Button(None)),
        ("colour", FieldValue::Button(Some("green".into()))),
        ("country", FieldValue::Choice(vec!["FR".into()])),
        ("person.first", FieldValue::Text("Ada".into())),
    ]
}

/// The filled fields as the tools read them, sorted by name: `[name, value, read-only,
/// required]`, a button's value its state (`Off` when off) and a choice's its one option.
pub fn field_facts(doc: &laminapdf_model::Document) -> Vec<Value> {
    facts_of(doc, &answers().map(|(name, _)| name))
}

/// [`field_facts`] for the fields `names`.
fn facts_of(doc: &laminapdf_model::Document, names: &[&str]) -> Vec<Value> {
    let form = doc.form().unwrap();
    let mut out: Vec<Value> = names
        .iter()
        .filter_map(|name| form.field_named(name))
        .map(|f| {
            let value = match &f.value {
                Some(FieldValue::Text(t)) => t.clone(),
                Some(FieldValue::Button(state)) => state.clone().unwrap_or_else(|| "Off".to_owned()),
                Some(FieldValue::Choice(c)) => c.join(", "),
                _ => String::new(),
            };
            json!([f.name, value, f.read_only(), f.required()])
        })
        .collect();
    out.sort_by_key(|v| v[0].to_string());
    out
}

pub fn filled(root: &Path, suite: &mut Suite) {
    let source = "forms/fields.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-fields-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let form = doc.form().unwrap();
        let ops: Vec<Op> = answers()
            .into_iter()
            .map(|(name, value)| SetFieldValue::new(form.field_named(name).unwrap().id.clone(), value).into())
            .collect();
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let fields = field_facts(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        if field_facts(&reopened) != fields
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened fields {:?} (repaired {}), expected {fields:?}",
                field_facts(&reopened),
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": fields,
        }));
        suite.outputs.push((file, output));
    }
}

/// The scripted form's fields the case changes or calculates.
const SCRIPTED: [&str; 4] = ["due", "qty", "sum", "total"];

/// What the scripted case must find after a save: the values, the Hidden flag of `price`'s
/// widget, and each field's helper calls read again.
fn scripted_facts(doc: &laminapdf_model::Document) -> (Vec<Value>, bool, Vec<bool>) {
    let form = doc.form().unwrap();
    let hidden = form.field_named("price").unwrap().widgets[0].flags.0 & 2 != 0;
    let read = ["due", "price", "total"]
        .iter()
        .map(|name| {
            let b = doc.field_behaviour(form.field_named(name).unwrap()).unwrap();
            b.format.is_some() || b.validate.is_some() || b.calculate.is_some()
        })
        .collect();
    (facts_of(doc, &SCRIPTED), hidden, read)
}

pub fn scripted(root: &Path, suite: &mut Suite) {
    let source = "forms/scripts.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-scripts-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let form = doc.form().unwrap();
        let id_of = |name: &str| form.field_named(name).unwrap().id.clone();
        let ops: Vec<Op> = vec![
            SetFieldValue::new(id_of("qty"), FieldValue::Text("4".into())).into(),
            SetFieldValue::new(id_of("due"), FieldValue::Text("1/2/2027".into())).into(),
            laminapdf_ops::SetFieldHidden::new(id_of("price"), true).into(),
        ];
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, _) = facts(&doc);
        let expected = scripted_facts(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = scripted_facts(&reopened);
        if found != expected || !expected.1 || reopened.was_repaired() {
            suite.failures.push(format!(
                "{id}: lamina reopened {found:?} (repaired {}), expected {expected:?}",
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": expected.0,
        }));
        suite.outputs.push((file, output));
    }
}

/// The fields the form data case fills or resets.
const FROM_DATA: [&str; 2] = ["country", "name"];

pub fn from_data(root: &Path, suite: &mut Suite) {
    let source = "forms/fields.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    let xfdf = std::fs::read(root.join("fixtures/forms/data/unknown-names.xfdf")).unwrap();
    let data = laminapdf_interchange::read_form_data(&xfdf, &laminapdf_syntax::Limits::default()).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-data-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let form = doc.form().unwrap();
        let plan = laminapdf_interchange::plan_form_data(&form, &data);
        doc.fill(plan.values, true).unwrap();
        let country = form.field_named("country").unwrap().id.clone();
        let reset = laminapdf_interchange::reset_values(&doc.form().unwrap(), Some(&[country])).unwrap();
        doc.fill(reset, true).unwrap();
        let (pages, rotations, info, _) = facts(&doc);
        let expected = facts_of(&doc, &FROM_DATA);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = facts_of(&reopened, &FROM_DATA);
        // The XFDF's name, and `country` emptied: it has no default.
        let filled = expected.first().is_some_and(|c| c[1] == "")
            && expected.get(1).is_some_and(|n| n[1] == "Katherine Johnson");
        if found != expected || !filled || plan.unknown.len() != 2 || reopened.was_repaired() {
            suite.failures.push(format!(
                "{id}: lamina reopened {found:?} (repaired {}), expected {expected:?}; unknown {:?}",
                reopened.was_repaired(),
                plan.unknown
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": expected,
        }));
        suite.outputs.push((file, output));
    }
}

/// Fields the flatten case leaves, which keep their values: `person.last` is a kid whose sibling
/// goes. Text fields only, which every tool reads alike (PDFium reads a list's first choice, and
/// pdf.js a radio group's export value).
const KEPT: [&str; 2] = ["address", "person.last"];

pub fn flattened(root: &Path, suite: &mut Suite) {
    let source = "forms/fields.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    let names = answers().map(|(name, _)| name);
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-flattened-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let form = doc.form().unwrap();
        let ids: Vec<_> = names.iter().map(|n| form.field_named(n).unwrap().id.clone()).collect();
        let widgets: usize = names.iter().map(|n| form.field_named(n).unwrap().widgets.len()).sum();
        let fills: Vec<Op> = answers()
            .into_iter()
            .map(|(name, value)| SetFieldValue::new(form.field_named(name).unwrap().id.clone(), value).into())
            .collect();
        doc.apply_all(Origin::Local, fills).unwrap();
        doc.apply_all(Origin::Local, [FlattenForm::new(ids, FlattenIntent::Print).into()])
            .unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let kept = facts_of(&doc, &KEPT);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let draws: usize = reopened
            .pages()
            .unwrap()
            .iter()
            .map(|p| {
                let content = reopened.cos().page_content(p.cos()).unwrap();
                String::from_utf8_lossy(&content).matches(" Do").count()
            })
            .sum();
        if !facts_of(&reopened, &names).is_empty()
            || facts_of(&reopened, &KEPT) != kept
            || draws < widgets
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened flattened fields {:?}, kept {:?} with {draws} drawings (repaired {}), expected none, {kept:?} and {widgets}",
                facts_of(&reopened, &names),
                facts_of(&reopened, &KEPT),
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": kept,
            "flattened": names,
        }));
        suite.outputs.push((file, output));
    }
}

/// The fields the authoring cases create, whose values every tool reads alike.
const AUTHORED: [&str; 5] = ["contact.email", "agree", "country", "notes", "plan"];

/// The ops of the first authoring case: a text field with a tooltip, a check box, a combo box, a
/// multi-line text field, a radio group, a list box and a push button with a submit action.
fn authoring_ops(doc: &Document) -> Vec<Op> {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{ButtonAction, CreateField, FieldOption, FieldSpec, SubmitEncoding, WidgetSpec};
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let widget = |y: f64| WidgetSpec::new(page.clone(), UserSpaceRect::from_corners(140.0, y, 300.0, y + 20.0));
    let countries = vec![FieldOption::new("UK"), FieldOption::new("FR").shown_as("France")];
    let submit = ButtonAction::SubmitForm {
        url: "https://example.org/form".into(),
        format: SubmitEncoding::Html,
        fields: Vec::new(),
        include: true,
    };
    vec![
        CreateField::new("contact.email", FieldSpec::text(), vec![widget(700.0)])
            .with_flags(laminapdf_model::FieldFlags::REQUIRED)
            .with_tooltip("Email address")
            .with_value(FieldValue::Text("ada@example.org".into()))
            .into(),
        CreateField::new("agree", FieldSpec::CheckBox, vec![widget(620.0)])
            .with_value(FieldValue::Button(Some("Yes".into())))
            .into(),
        CreateField::new(
            "country",
            FieldSpec::ComboBox {
                options: countries.clone(),
                editable: false,
            },
            vec![widget(660.0)],
        )
        .with_value(FieldValue::Choice(vec!["FR".into()]))
        .into(),
        CreateField::new("notes", FieldSpec::text(), vec![widget(580.0)])
            .with_flags(laminapdf_model::FieldFlags::MULTILINE)
            .with_value(FieldValue::Text("Hello".into()))
            .into(),
        CreateField::new(
            "plan",
            FieldSpec::radio_group(),
            vec![widget(540.0).exporting("free"), widget(500.0).exporting("team")],
        )
        .with_value(FieldValue::Button(Some("team".into())))
        .into(),
        CreateField::new(
            "langs",
            FieldSpec::ListBox {
                options: countries,
                multi_select: false,
            },
            vec![widget(440.0)],
        )
        .into(),
        CreateField::new(
            "send",
            FieldSpec::PushButton {
                caption: "Send".into(),
                action: Some(submit),
            },
            vec![widget(400.0)],
        )
        .into(),
    ]
}

/// What the first authoring case's file must hold besides the values the tools read: each
/// created field's kind, the tooltip and the push button's action.
fn authored_extras(doc: &laminapdf_model::Document) -> Vec<String> {
    let form = doc.form().unwrap();
    let kind = |n: &str| form.field_named(n).map_or("missing", |f| f.kind.as_str()).to_owned();
    let tip = form
        .field_named("contact.email")
        .and_then(|f| f.tooltip.clone())
        .unwrap_or_default();
    let action = form
        .field_named("send")
        .and_then(|f| doc.form_actions(f).ok())
        .map_or(0, |a| a.len());
    vec![kind("langs"), kind("send"), kind("plan"), tip, action.to_string()]
}

pub fn authored(root: &Path, suite: &mut Suite) {
    let source = "forms/blank-page.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-authored-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let ops = authoring_ops(&doc);
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let expected = facts_of(&doc, &AUTHORED);
        let extras = authored_extras(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = facts_of(&reopened, &AUTHORED);
        if found != expected
            || expected.len() != AUTHORED.len()
            || authored_extras(&reopened) != extras
            || extras[..2] != ["listBox", "pushButton"]
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened fields {found:?} {:?} (repaired {}), expected {expected:?} {extras:?}",
                authored_extras(&reopened),
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": expected,
        }));
        suite.outputs.push((file, output));
    }
}

/// A field created in a tagged file, with its tooltip: it reopens with the tooltip and one more
/// `Form` element than the file had.
pub fn authored_tagged(root: &Path, suite: &mut Suite) {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{CreateField, FieldSpec, WidgetSpec};
    let source = "forms/tagged-form.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    let forms = |doc: &laminapdf_model::Document| {
        doc.structure()
            .unwrap()
            .map_or(0, |tree| tree.elements().iter().filter(|e| e.kind == b"Form").count())
    };
    let id = "forms-authored-tagged-incremental";
    let mut doc = Document::open(bytes, OpenOptions::default())
        .unwrap()
        .with_appearances(laminapdf_build::AnnotationAppearances);
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let rect = UserSpaceRect::from_corners(140.0, 650.0, 300.0, 670.0);
    let op = CreateField::new("email", FieldSpec::text(), vec![WidgetSpec::new(page, rect)])
        .with_tooltip("Email address")
        .with_value(FieldValue::Text("ada@example.org".into()));
    let before = forms(&doc);
    doc.apply_all(Origin::Local, [op.into()]).unwrap();
    let (pages, rotations, info, _) = facts(&doc);
    let expected = facts_of(&doc, &["email"]);
    let mut output = Vec::new();
    let report = doc
        .save(&mut output, &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap();
    suite.saved += 1;
    let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
    let tip = reopened
        .form()
        .unwrap()
        .field_named("email")
        .and_then(|f| f.tooltip.clone());
    if facts_of(&reopened, &["email"]) != expected
        || tip.as_deref() != Some("Email address")
        || forms(&reopened) != before + 1
        || reopened.was_repaired()
    {
        suite.failures.push(format!(
            "{id}: lamina reopened tooltip {tip:?} and {} Form elements (repaired {}), expected {} and a tooltip",
            forms(&reopened),
            reopened.was_repaired(),
            before + 1
        ));
    }
    let file = format!("{id}.pdf");
    suite.manifest.push(json!({
        "file": &file,
        "source": source,
        "mode": format!("{:?}", report.mode()),
        "pages": pages,
        "rotations": rotations,
        "title": info[0],
        "info": null,
        "encrypted": false,
        "direct_info": false,
        "invalidated": 0,
        "fields": expected,
    }));
    suite.outputs.push((file, output));
}

/// The fields the configuration case changes, whose values every tool reads alike.
const CONFIGURED: [&str; 4] = ["name", "region.country", "address", "pin"];

/// What the configuration case's file must hold besides the values the tools read: the tooltip,
/// the required flag, the number of widgets of `pin`, `size` and `colour`, `address`'s place, the
/// options `country` has and the check box's tooltip.
fn configured_extras(doc: &laminapdf_model::Document) -> Vec<String> {
    let form = doc.form().unwrap();
    let field = |n: &str| form.field_named(n).unwrap();
    let place = field("address").widgets[0].rect.map(|r| (r.x0.round(), r.y0.round()));
    vec![
        field("name").tooltip.clone().unwrap_or_default(),
        field("name").required().to_string(),
        field("pin").widgets.len().to_string(),
        field("size").widgets.len().to_string(),
        format!("{place:?}"),
        form.field_named("country").is_none().to_string(),
        field("colour").widgets.len().to_string(),
        field("region.country").options.len().to_string(),
        field("agree").tooltip.clone().unwrap_or_default(),
    ]
}

pub fn configured(root: &Path, suite: &mut Suite) {
    use laminapdf_model::{FieldFlags, UserSpaceRect};
    use laminapdf_ops::{AddWidget, FieldOption, MoveWidget, RemoveWidget, RenameField, UpdateFieldDef, WidgetSpec};
    let source = "forms/fields.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-configured-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let form = doc.form().unwrap();
        let field = |n: &str| form.field_named(n).unwrap();
        let first_page = doc.pages().unwrap().iter().next().unwrap().id().clone();
        let mut options: Vec<FieldOption> = field("country")
            .options
            .iter()
            .map(|o| FieldOption::new(o.export.clone()).shown_as(o.display.clone()))
            .collect();
        options.push(FieldOption::new("DE"));
        let ops: Vec<Op> = vec![
            UpdateFieldDef::new(field("name").id.clone())
                .with_tooltip("Your name")
                .with_flags(FieldFlags::REQUIRED)
                .into(),
            RenameField::new(field("country").id.clone(), "region.country").into(),
            MoveWidget::new(
                field("address").widgets[0].id.clone(),
                UserSpaceRect::from_corners(60.0, 420.0, 300.0, 444.0),
            )
            .into(),
            AddWidget::new(
                field("pin").id.clone(),
                WidgetSpec::new(
                    first_page.clone(),
                    UserSpaceRect::from_corners(60.0, 360.0, 200.0, 380.0),
                ),
            )
            .into(),
            RemoveWidget::new(field("size").widgets[1].id.clone()).into(),
            UpdateFieldDef::new(field("agree").id.clone())
                .with_tooltip("Agree")
                .into(),
            UpdateFieldDef::new(field("submit").id.clone())
                .with_caption("Send now")
                .into(),
            UpdateFieldDef::new(field("country").id.clone())
                .with_options(options)
                .into(),
            AddWidget::new(
                field("colour").id.clone(),
                WidgetSpec::new(
                    first_page.clone(),
                    UserSpaceRect::from_corners(60.0, 300.0, 76.0, 316.0),
                )
                .exporting("blue"),
            )
            .into(),
        ];
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let expected = facts_of(&doc, &CONFIGURED);
        let extras = configured_extras(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = facts_of(&reopened, &CONFIGURED);
        if found != expected
            || expected.len() != CONFIGURED.len()
            || configured_extras(&reopened) != extras
            || extras[2..4] != ["2", "1"]
            || extras[6] != "4"
            || extras[8] != "Agree"
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened fields {found:?} {:?} (repaired {}), expected {expected:?} {extras:?}",
                configured_extras(&reopened),
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "fields": expected,
        }));
        suite.outputs.push((file, output));
    }
}

/// What the signature case's file holds: each field's kind and whether it is signed, its lock
/// and seed values, and the form's `/SigFlags`.
fn signature_facts(doc: &laminapdf_model::Document) -> Vec<String> {
    let form = doc.form().unwrap();
    let mut out: Vec<String> = ["approval", "countersign"]
        .iter()
        .map(|name| {
            let f = form.field_named(name).unwrap();
            let lock = f
                .lock
                .as_ref()
                .map(|l| format!("{} {:?} {:?}", l.action.as_str(), l.fields, l.permission));
            let seed = f
                .seed
                .as_ref()
                .map(|s| format!("{:?} {:?} {:?}", s.sub_filters, s.reasons, s.required));
            format!("{name}: {} signed {} {lock:?} {seed:?}", f.kind.as_str(), f.signed)
        })
        .collect();
    let catalog = doc.catalog().unwrap();
    let acro = catalog.get("AcroForm").and_then(|v| doc.deref(v).ok());
    out.push(format!(
        "sigflags {:?}",
        acro.and_then(|a| a.as_dict().and_then(|d| d.get_int("SigFlags")))
    ));
    out
}

pub fn authored_signatures(root: &Path, suite: &mut Suite) {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{CreateField, FieldSpec, LockSpec, SeedValue, WidgetSpec};
    let source = "forms/blank-page.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-signatures-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
        let approval = FieldSpec::Signature {
            lock: Some(LockSpec::include(["name"]).certifying(2)),
            seed: Some(
                SeedValue::new()
                    .with_sub_filters(["ETSI.CAdES.detached"])
                    .with_reasons(["I approve"])
                    .requiring(laminapdf_model::SeedEntry::Reasons),
            ),
        };
        let ops: Vec<Op> = vec![
            CreateField::new(
                "approval",
                approval,
                vec![WidgetSpec::new(
                    page.clone(),
                    UserSpaceRect::from_corners(140.0, 100.0, 340.0, 150.0),
                )],
            )
            .into(),
            CreateField::new(
                "countersign",
                FieldSpec::signature(),
                vec![WidgetSpec::new(page, UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0))],
            )
            .into(),
        ];
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let expected = signature_facts(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = signature_facts(&reopened);
        if found != expected
            || !found[0].starts_with("approval: signature signed false Some(\"include")
            || found[2] != "sigflags Some(1)"
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened {found:?} (repaired {}), expected {expected:?}",
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
        }));
        suite.outputs.push((file, output));
    }
}

/// What the behaviour case's file holds: each field's helper calls, `/CO`, and the page's tab
/// order, as text.
fn behaviour_facts(doc: &laminapdf_model::Document) -> Vec<String> {
    let form = doc.form().unwrap();
    let mut out: Vec<String> = ["price", "qty", "total"]
        .iter()
        .map(|name| {
            let f = form.field_named(name).unwrap();
            let b = doc.field_behaviour(f).unwrap();
            format!(
                "{name}: {:?} {:?} {:?} {:?}",
                b.format, b.keystroke, b.validate, b.calculate
            )
        })
        .collect();
    let catalog = doc.catalog().unwrap();
    let acro = catalog.get("AcroForm").and_then(|v| doc.deref(v).ok());
    let order: Vec<String> = acro
        .and_then(|a| a.as_dict().and_then(|d| d.get("CO").cloned()))
        .and_then(|co| doc.deref(&co).ok().and_then(|o| o.as_array().map(<[_]>::to_vec)))
        .unwrap_or_default()
        .iter()
        .filter_map(laminapdf_cos::Object::as_ref)
        .filter_map(|r| form.field(&laminapdf_model::FieldId::object(r)).map(|f| f.name.clone()))
        .collect();
    out.push(format!("order {order:?}"));
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let tabs = doc.tab_order(&page).unwrap();
    let names: Vec<String> = tabs
        .widgets
        .iter()
        .filter_map(|w| {
            form.fields.iter().find(|f| {
                f.widgets
                    .iter()
                    .any(|x| x.id.as_lamina_id().obj_ref() == Some(w.widget))
            })
        })
        .map(|f| f.name.clone())
        .collect();
    out.push(format!("tabs {:?} {names:?}", tabs.tabs));
    out
}

pub fn authored_behaviour(root: &Path, suite: &mut Suite) {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{
        CalculateSpec, CreateField, FieldSpec, FormatSpec, FunctionSpec, SetCalculationOrder, SetFieldBehaviour,
        SetTabOrder, TabOrderSpec, ValidateSpec, WidgetSpec,
    };
    let source = "forms/blank-page.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
        let id = format!("forms-behaviour-{mode:?}").to_lowercase();
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
        let create = |name: &str, y: f64| -> Op {
            CreateField::new(
                name,
                FieldSpec::text(),
                vec![WidgetSpec::new(
                    page.clone(),
                    UserSpaceRect::from_corners(140.0, y, 340.0, y + 20.0),
                )],
            )
            .into()
        };
        let created = doc
            .apply_all(
                Origin::Local,
                vec![create("price", 100.0), create("qty", 140.0), create("total", 180.0)],
            )
            .unwrap();
        let ids = created.created_fields;
        let money = FormatSpec::Number {
            decimals: 2,
            separator: None,
            negative: None,
            currency: Some("$".to_owned()),
            prepend: true,
        };
        let widgets: Vec<_> = created.created_annotations.iter().rev().cloned().collect();
        let ops: Vec<Op> = vec![
            SetFieldBehaviour::new(ids[0].clone())
                .with_format(Some(money.clone()))
                .with_validate(Some(ValidateSpec::new(Some(0.0), Some(10000.0))))
                .into(),
            SetFieldBehaviour::new(ids[2].clone())
                .with_format(Some(money))
                .with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["price", "qty"])))
                .into(),
            SetCalculationOrder::new(vec![ids[2].clone()]).into(),
            SetTabOrder::new(page, TabOrderSpec::Custom { widgets }).into(),
        ];
        doc.apply_all(Origin::Local, ops).unwrap();
        let (pages, rotations, info, labels) = facts(&doc);
        let expected = behaviour_facts(&doc);
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let found = behaviour_facts(&reopened);
        if found != expected
            || !found[0].contains("NumberFormat")
            || !found[2].contains("SimpleCalculate")
            || found[3] != "order [\"total\"]"
            || !found[4].starts_with("tabs None [\"total\", \"qty\", \"price\"]")
            || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
            || reopened.was_repaired()
        {
            suite.failures.push(format!(
                "{id}: lamina reopened {found:?} (repaired {}), expected {expected:?}",
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info[0],
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
        }));
        suite.outputs.push((file, output));
    }
}

/// What the signed case's file holds: whether each of its signature fields is signed, and the
/// form's `/SigFlags`.
fn signed_facts(doc: &laminapdf_model::Document) -> Vec<String> {
    let form = doc.form().unwrap();
    let mut out: Vec<String> = ["approval", "countersign"]
        .iter()
        .map(|name| {
            let f = form.field_named(name).unwrap();
            format!("{name}: {} signed {}", f.kind.as_str(), f.signed)
        })
        .collect();
    let catalog = doc.catalog().unwrap();
    let acro = catalog.get("AcroForm").and_then(|v| doc.deref(v).ok());
    out.push(format!(
        "sigflags {:?}",
        acro.and_then(|a| a.as_dict().and_then(|d| d.get_int("SigFlags")))
    ));
    out
}

pub fn signed(root: &Path, suite: &mut Suite) {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{Sign, SignParams};
    use laminapdf_sign::SoftwareSigner;
    use laminapdf_sign::test_support::p256_identity;
    let source = "forms/blank-page.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    let id = p256_identity();
    let signer = SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap();
    let when: laminapdf_model::PdfDate = "D:20261130120000Z".parse().unwrap();
    let mut doc = Document::open(bytes, OpenOptions::default())
        .unwrap()
        .with_appearances(laminapdf_build::AnnotationAppearances);
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let (pages, rotations, info, labels) = facts(&doc);
    let boxes = [
        ("approval", UserSpaceRect::from_corners(140.0, 100.0, 340.0, 150.0)),
        ("countersign", UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0)),
    ];
    let mut output = Vec::new();
    for (name, rect) in boxes {
        let params = SignParams::new(when).with_reason("I approve");
        doc.apply_all(
            Origin::Local,
            [Sign::new_field(page.clone(), rect, name, params).into()],
        )
        .unwrap();
        output = laminapdf_sign::sign_document(&mut doc, &signer).unwrap();
    }
    suite.saved += 1;
    let id = "forms-signed";
    let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
    let found = signed_facts(&reopened);
    if found
        != [
            "approval: signature signed true",
            "countersign: signature signed true",
            "sigflags Some(3)",
        ]
        || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels)
        || reopened.was_repaired()
    {
        suite.failures.push(format!(
            "{id}: lamina reopened {found:?} (repaired {})",
            reopened.was_repaired()
        ));
    }
    let file = format!("{id}.pdf");
    suite.manifest.push(json!({
        "file": &file,
        "source": source,
        "mode": "Incremental",
        "pages": pages,
        "rotations": rotations,
        "title": info[0],
        "info": null,
        "encrypted": false,
        "direct_info": false,
        "invalidated": 0,
    }));
    suite.outputs.push((file, output));
}

/// Whether a certification at `level` (1, 2 or 3) lets a change of `class` through: ISO 32000-2
/// §12.8.2.2, Table 257. Everything the table doesn't name (the metadata, the pages, the content
/// and the document's structure) is refused.
fn table_allows(level: u8, class: laminapdf_ops::ModificationClass) -> bool {
    use laminapdf_ops::ModificationClass as C;
    match class {
        // Filling in forms and signing: levels 2 and 3.
        C::FormFill | C::Signature => level >= 2,
        // Creating, deleting and modifying annotations: level 3 only.
        C::Annotation => level == 3,
        _ => false,
    }
}

/// Every class of change an op can be.
const CLASSES: [laminapdf_ops::ModificationClass; 7] = {
    use laminapdf_ops::ModificationClass as C;
    [
        C::Metadata,
        C::FormFill,
        C::Annotation,
        C::Signature,
        C::PageStructure,
        C::Content,
        C::Document,
    ]
};

/// What the planner says of the file a certification wrote, `id` its case: the level read back,
/// the verdict on each class against the table, and the verdicts on filling the locked field
/// `number` and the free field `item1`.
fn check_certified(suite: &mut Suite, id: &str, output: &[u8], level: u8, locked: bool) {
    use laminapdf_save::{DocMdpPermission, Restriction, SavePlanner};
    let reopened = Document::open(output.to_vec(), OpenOptions::default()).unwrap();
    let planner = SavePlanner::new(&reopened).unwrap();
    let constraint = planner.constraint();
    let read = constraint.doc_mdp.as_ref().map(|d| (d.permission.p(), d.assumed));
    if read != Some((level, false)) || constraint.signatures.len() != 1 || reopened.was_repaired() {
        suite.failures.push(format!(
            "{id}: lamina read the certification as {read:?} and {} signatures (repaired {})",
            constraint.signatures.len(),
            reopened.was_repaired()
        ));
    }
    // A lock holds every form change to its fields, so the table is read without that class.
    for class in CLASSES
        .into_iter()
        .filter(|c| !locked || *c != laminapdf_ops::ModificationClass::FormFill)
    {
        let allowed = planner.would_violate_class(class).is_empty();
        if allowed != table_allows(level, class) {
            suite
                .failures
                .push(format!("{id}: {class:?} at level {level}: allowed {allowed}"));
        }
    }
    let form = reopened.form().unwrap();
    let verdict = |name: &str| {
        let field = form.field_named(name).unwrap().id.clone();
        let op: Op = SetFieldValue::new(field, FieldValue::Text("7".into())).into();
        planner
            .would_violate(&op)
            .iter()
            .map(|v| v.restriction)
            .collect::<Vec<_>>()
    };
    let stops = [if level == 1 {
        Restriction::DocMdp(DocMdpPermission::NoChanges)
    } else {
        Restriction::FieldMdp
    }];
    let (on_number, on_item) = (verdict("number"), verdict("item1"));
    let wanted_number: &[Restriction] = if level == 1 || locked { &stops } else { &[] };
    let wanted_item: &[Restriction] = if level == 1 { &stops } else { &[] };
    if on_number != wanted_number || on_item != wanted_item {
        suite
            .failures
            .push(format!("{id}: filling gave {on_number:?} and {on_item:?}"));
    }
}

/// The manifest entry of an incremental save of `source`.
fn manifest_entry(file: &str, source: &str, facts: &(usize, Vec<u16>, Vec<Option<String>>)) -> Value {
    json!({
        "file": file,
        "source": source,
        "mode": "Incremental",
        "pages": facts.0,
        "rotations": facts.1,
        "title": facts.2[0],
        "info": null,
        "encrypted": false,
        "direct_info": false,
        "invalidated": 0,
    })
}

/// Opens the certified `doc`, fills `item1` as its level allows, saves it incrementally and
/// reopens it: the certification, the lock and the value must all be there, and nothing
/// invalidated.
fn fill_and_reopen(doc: &mut Document, suite: &mut Suite, id: &str, level: u8, locked: bool) -> Vec<u8> {
    use laminapdf_save::{Restriction, SavePlanner};
    let item = doc.form().unwrap().field_named("item1").unwrap().id.clone();
    let number = doc.form().unwrap().field_named("number").unwrap().id.clone();
    doc.apply_all(
        Origin::Local,
        [SetFieldValue::new(item, FieldValue::Text("Widgets".into())).into()],
    )
    .unwrap();
    let mut output = Vec::new();
    let report = doc
        .save(&mut output, &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap();
    suite.saved += 1;
    let again = Document::open(output.clone(), OpenOptions::default()).unwrap();
    let kept = SavePlanner::new(&again).unwrap();
    let doc_mdp = kept.constraint().doc_mdp.as_ref().map(|d| d.permission.p());
    let value = facts_of(&again, &["item1"]);
    let refill: Op = SetFieldValue::new(number, FieldValue::Text("8".into())).into();
    let still_locked = kept
        .would_violate(&refill)
        .iter()
        .any(|v| v.restriction == Restriction::FieldMdp);
    if doc_mdp != Some(level)
        || !report.invalidated().is_empty()
        || value != [json!(["item1", "Widgets", false, false])]
        || still_locked != locked
    {
        suite
            .failures
            .push(format!("{id}: reopened {doc_mdp:?}, {value:?}, locked {still_locked}"));
    }
    output
}

pub fn certified(root: &Path, suite: &mut Suite) {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::{DocMdpLevel, LockSpec, Sign, SignParams};
    use laminapdf_sign::SoftwareSigner;
    use laminapdf_sign::test_support::p256_identity;
    let source = "forms/invoice.pdf";
    let bytes = std::fs::read(root.join("fixtures").join(source)).unwrap();
    let key = p256_identity();
    let signer = SoftwareSigner::from_pkcs8_der(&key.pkcs8, key.certificates.clone()).unwrap();
    let when: laminapdf_model::PdfDate = "D:20261130120000Z".parse().unwrap();
    for level in DocMdpLevel::ALL {
        let p = level.p();
        let id = format!("forms-certified-p{p}");
        let mut doc = Document::open(bytes.clone(), OpenOptions::default())
            .unwrap()
            .with_appearances(laminapdf_build::AnnotationAppearances);
        let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
        let (pages, rotations, info, _) = facts(&doc);
        let shape = (pages, rotations, info);
        let mut params = SignParams::new(when).with_certify(level);
        let locked = level == DocMdpLevel::FormFill;
        if locked {
            params = params.with_lock(LockSpec::include(["number"]));
        }
        let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
        doc.apply_all(Origin::Local, [Sign::new_field(page, rect, "certify", params).into()])
            .unwrap();
        let output = laminapdf_sign::sign_document(&mut doc, &signer).unwrap();
        suite.saved += 1;
        check_certified(suite, &id, &output, p, locked);
        let file = format!("{id}.pdf");
        suite.manifest.push(manifest_entry(&file, source, &shape));
        suite.outputs.push((file, output));
        // Open, change within what the level allows, save, reopen.
        if p >= 2 {
            let output = fill_and_reopen(&mut doc, suite, &id, p, locked);
            let file = format!("{id}-filled.pdf");
            suite.manifest.push(manifest_entry(&file, source, &shape));
            suite.outputs.push((file, output));
        }
    }
}
