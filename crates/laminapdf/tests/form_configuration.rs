//! Changing, renaming and moving form fields through the façade (todo E9e): each change on
//! `fixtures/forms/nested-names.pdf` or `fields.pdf` saved into a byte golden in
//! `fixtures/golden/forms/authoring/`, the same state saved to the same bytes twice, and the saved
//! file read again. `UPDATE_GOLDEN=1` rewrites the goldens.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests: a panic is a test failure")]

use laminapdf::{
    AddWidget, Document, FieldFlags, FieldId, FieldOption, FieldTextStyle, MoveWidget, Op, OpenOptions, RemoveWidget,
    RenameField, SaveMode, SaveOptions, UpdateFieldDef, UserSpaceRect, WidgetSpec,
};
use laminapdf_test_fixtures::{fixture, fixtures_dir};

fn open(name: &str) -> Document {
    Document::open_bytes(fixture(&format!("forms/{name}")), OpenOptions::new()).unwrap()
}

fn id(s: &str) -> FieldId {
    s.parse().unwrap()
}

fn rect(x: f64, y: f64) -> UserSpaceRect {
    UserSpaceRect::from_corners(x, y, x + 200.0, y + 22.0)
}

/// The ops of the scenario `name`, and the fixture they apply to.
fn scenario(name: &str) -> (&'static str, Vec<Op>) {
    match name {
        "rename-leaf" => (
            "nested-names.pdf",
            vec![RenameField::new(id("f10.0"), "address.road").into()],
        ),
        "rename-to-root" => ("nested-names.pdf", vec![RenameField::new(id("f10.0"), "street").into()]),
        "rename-new-parents" => (
            "nested-names.pdf",
            vec![RenameField::new(id("f14.0"), "address.geo.altitude.notes").into()],
        ),
        "update-definition" => {
            let mut style = FieldTextStyle::default();
            style.size = 12.0;
            (
                "fields.pdf",
                vec![
                    UpdateFieldDef::new(id("f10.0"))
                        .with_tooltip("Your full name")
                        .with_flags(FieldFlags::REQUIRED)
                        .with_style(style)
                        .with_max_len(Some(40))
                        .into(),
                ],
            )
        }
        "update-options" => (
            "fields.pdf",
            vec![
                UpdateFieldDef::new(id("f20.0"))
                    .with_options(vec![
                        FieldOption::new("UK").shown_as("United Kingdom"),
                        FieldOption::new("FR"),
                        FieldOption::new("DE"),
                    ])
                    .into(),
            ],
        ),
        "move-widget" => (
            "fields.pdf",
            vec![MoveWidget::new("a10.0".parse().unwrap(), rect(100.0, 600.0)).into()],
        ),
        "show-twice" => {
            let page = "p4.0".parse().unwrap();
            (
                "fields.pdf",
                vec![AddWidget::new(id("f10.0"), WidgetSpec::new(page, rect(100.0, 500.0))).into()],
            )
        }
        "remove-option" => ("fields.pdf", vec![RemoveWidget::new("a19.0".parse().unwrap()).into()]),
        other => panic!("no scenario {other}"),
    }
}

const SCENARIOS: [&str; 8] = [
    "rename-leaf",
    "rename-to-root",
    "rename-new-parents",
    "update-definition",
    "update-options",
    "move-widget",
    "show-twice",
    "remove-option",
];

fn changed(name: &str) -> Vec<u8> {
    let (fixture_name, ops) = scenario(name);
    let mut doc = open(fixture_name);
    doc.apply(ops).unwrap();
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
fn every_change_saves_into_its_golden() {
    for name in SCENARIOS {
        check_golden(&format!("configure-{name}.pdf"), &changed(name));
    }
}

#[test]
fn the_same_change_saves_the_same_bytes() {
    for name in SCENARIOS {
        assert_eq!(changed(name), changed(name), "{name}");
    }
}

fn names(bytes: Vec<u8>) -> Vec<String> {
    let doc = Document::open_bytes(bytes, OpenOptions::new()).unwrap();
    doc.form().unwrap().fields.into_iter().map(|f| f.name).collect()
}

#[test]
fn a_saved_rename_reads_back_under_its_new_name_and_nothing_else_changes() {
    let before = names(fixture("forms/nested-names.pdf"));
    let after = names(changed("rename-to-root"));
    let mut expected: Vec<String> = before
        .iter()
        .map(|n| {
            if n == "address.street" {
                "street".into()
            } else {
                n.clone()
            }
        })
        .collect();
    let mut got = after;
    expected.sort();
    got.sort();
    assert_eq!(got, expected);
}

#[test]
fn a_field_shown_twice_reads_back_with_two_widgets() {
    let doc = Document::open_bytes(changed("show-twice"), OpenOptions::new()).unwrap();
    let fields = doc.form().unwrap().fields;
    let name = fields.iter().find(|f| f.name == "name").unwrap();
    assert_eq!(name.widgets.len(), 2);
}
