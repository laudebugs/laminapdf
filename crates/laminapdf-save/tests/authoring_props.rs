//! Property test (ADR 0018 tier 5) for `CreateField` and `DeleteField` (E9b, ADR 0006 §3): over
//! random sequences of creations and deletions, each its own transaction, undoing every step
//! leaves the overlay empty and the next save byte-identical to the base; redoing every step
//! saves the bytes the applied document saved; and the same state saves the same bytes twice.
//! Seed fixed (`SEED`) so failures reproduce.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::fixture;
use common::save::{ModeSaves as _, editable};
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::UserSpaceRect;
use laminapdf_ops::{
    CreateField, DeleteField, Document, FieldOption, FieldSpec, Op, Origin, SubmitEncoding, WidgetSpec,
};
use laminapdf_save::SaveOptions;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const SEED: u64 = 0xe9b_f1e1d;

/// What a step does: create the field of kind `.0` (named for its place, so no two clash), or
/// delete the `.0`th field the form has then.
#[derive(Debug, Clone, Copy)]
enum Step {
    Create(usize),
    Delete(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![(0usize..7).prop_map(Step::Create), (0usize..8).prop_map(Step::Delete)]
}

fn spec(kind: usize) -> FieldSpec {
    let options = vec![FieldOption::new("a"), FieldOption::new("b").shown_as("Bee")];
    match kind {
        0 => FieldSpec::text(),
        1 => FieldSpec::CheckBox,
        2 => FieldSpec::radio_group(),
        3 => FieldSpec::ComboBox {
            options,
            editable: true,
        },
        4 => FieldSpec::ListBox {
            options,
            multi_select: true,
        },
        5 => FieldSpec::PushButton {
            caption: "Go".into(),
            action: Some(laminapdf_ops::ButtonAction::SubmitForm {
                url: "https://example.org".into(),
                format: SubmitEncoding::Html,
                fields: vec![],
                include: true,
            }),
        },
        _ => FieldSpec::Text {
            max_len: Some(8),
            comb: true,
        },
    }
}

fn op(doc: &Document, step: Step, n: usize) -> Option<Op> {
    match step {
        Step::Create(kind) => {
            let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
            let y = 100.0 + 30.0 * f64::from(u32::try_from(n).unwrap());
            let rect = |x: f64| UserSpaceRect::from_corners(x, y, x + 40.0, y + 20.0);
            let widgets = vec![
                WidgetSpec::new(page.clone(), rect(50.0)).exporting("one"),
                WidgetSpec::new(page, rect(120.0)).exporting("two words"),
            ];
            let widgets = if kind == 2 { widgets } else { widgets[..1].to_vec() };
            Some(CreateField::new(format!("group{}.f{n}", n % 2), spec(kind), widgets).into())
        }
        Step::Delete(at) => {
            let form = doc.form().unwrap();
            let field = form.fields.get(at % form.fields.len().max(1))?;
            Some(DeleteField::new(field.id.clone()).into())
        }
    }
}

fn open(name: &str) -> Document {
    editable(&fixture(&format!("forms/{name}"))).with_appearances(AnnotationAppearances)
}

fn saved(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_incremental(&mut out, &SaveOptions::new()).unwrap();
    out
}

fn check(name: &str, steps: &[Step]) -> Result<(), TestCaseError> {
    let base = fixture(&format!("forms/{name}"));
    let mut doc = open(name);
    let mut applied = 0;
    for (n, s) in steps.iter().enumerate() {
        if let Some(op) = op(&doc, *s, n) {
            doc.apply_all(Origin::Local, [op]).unwrap();
            applied += 1;
        }
    }
    // The same steps in a second document, saved: what the first must save again after undoing
    // and redoing them (a save stamps the document, so the first is not saved before).
    let mut twin = open(name);
    for (n, s) in steps.iter().enumerate() {
        if let Some(op) = op(&twin, *s, n) {
            twin.apply_all(Origin::Local, [op]).unwrap();
        }
    }
    let after = saved(&mut twin);
    for _ in 0..applied {
        doc.undo().unwrap();
    }
    prop_assert!(doc.overlay().is_empty(), "undo left changes in the overlay");
    prop_assert_eq!(saved(&mut doc), base, "the save after undoing is not the base");
    for _ in 0..applied {
        doc.redo().unwrap();
    }
    prop_assert_eq!(saved(&mut doc), after, "redo saved other bytes");
    Ok(())
}

#[test]
fn undo_leaves_the_overlay_empty_and_redo_saves_the_same_bytes() {
    for name in ["blank-page.pdf", "nested-names.pdf", "fields.pdf", "actions.pdf"] {
        eprintln!("proptest seed: {SEED:#x}");
        let mut runner = TestRunner::new(Config {
            cases: 24,
            rng_seed: RngSeed::Fixed(SEED),
            failure_persistence: None,
            ..Config::default()
        });
        let steps = proptest::collection::vec(step(), 1..6);
        let result = runner.run(&steps, |steps| check(name, &steps));
        assert!(result.is_ok(), "{name}: {result:?}");
    }
}
