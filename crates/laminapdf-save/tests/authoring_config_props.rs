//! Property test (ADR 0018 tier 5) for `UpdateFieldDef`, `RenameField`, `MoveWidget`, `AddWidget`
//! and `RemoveWidget` (E9e, ADR 0006 §3): over random sequences of the five ops on forms with
//! nested names, radio groups and lists, each its own transaction, undoing every step leaves the
//! overlay empty and the next save byte-identical to the base; redoing every step saves the bytes
//! the applied document saved. An op the document refuses is skipped. Seed fixed (`SEED`) so
//! failures reproduce.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::{ModeSaves as _, editable};
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{FieldKind, UserSpaceRect};
use laminapdf_ops::{
    AddWidget, Document, FieldOption, FieldTextStyle, MoveWidget, Op, Origin, RemoveWidget, RenameField,
    UpdateFieldDef, WidgetSpec,
};
use laminapdf_save::SaveOptions;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const SEED: u64 = 0xe9e_c0f1;

/// What a step does to the `.0`th field the form has then.
#[derive(Debug, Clone, Copy)]
enum Step {
    Tooltip(usize),
    Style(usize),
    Options(usize),
    Rename(usize),
    Move(usize),
    Add(usize),
    Remove(usize),
    RemoveFirst(usize),
}

fn step() -> impl Strategy<Value = Step> {
    (0usize..8, 0usize..16).prop_map(|(kind, at)| match kind {
        0 => Step::Tooltip(at),
        1 => Step::Style(at),
        2 => Step::Options(at),
        3 => Step::Rename(at),
        4 => Step::Move(at),
        5 => Step::Add(at),
        6 => Step::Remove(at),
        _ => Step::RemoveFirst(at),
    })
}

fn op(doc: &Document, step: Step, n: usize) -> Option<Op> {
    let form = doc.form().unwrap();
    let pick = |at: usize| form.fields.get(at % form.fields.len().max(1));
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let y = 40.0 + 20.0 * f64::from(u32::try_from(n).unwrap());
    let rect = UserSpaceRect::from_corners(30.0, y, 130.0, y + 16.0);
    Some(match step {
        Step::Tooltip(at) => UpdateFieldDef::new(pick(at)?.id.clone())
            .with_tooltip(format!("label {n}"))
            .into(),
        Step::Style(at) => {
            let mut style = FieldTextStyle::default();
            style.size = 9.0 + f64::from(u32::try_from(n).unwrap());
            UpdateFieldDef::new(pick(at)?.id.clone()).with_style(style).into()
        }
        Step::Options(at) => {
            let f = pick(at)?;
            if !matches!(f.kind, FieldKind::ComboBox | FieldKind::ListBox) {
                return None;
            }
            UpdateFieldDef::new(f.id.clone())
                .with_options(vec![FieldOption::new("a"), FieldOption::new("b").shown_as("Bee")])
                .into()
        }
        Step::Rename(at) => {
            let name = if n.is_multiple_of(2) {
                format!("renamed{n}")
            } else {
                format!("grp{}.renamed{n}", n % 3)
            };
            RenameField::new(pick(at)?.id.clone(), name).into()
        }
        Step::Move(at) => MoveWidget::new(pick(at)?.widgets.first()?.id.clone(), rect).into(),
        Step::Add(at) => {
            let f = pick(at)?;
            let widget = WidgetSpec::new(page, rect);
            let widget = if f.kind == FieldKind::RadioGroup {
                widget.exporting(format!("added{n}"))
            } else {
                widget
            };
            AddWidget::new(f.id.clone(), widget).into()
        }
        Step::Remove(at) => RemoveWidget::new(pick(at)?.widgets.last()?.id.clone()).into(),
        // Not the last: the buttons after it move up.
        Step::RemoveFirst(at) => RemoveWidget::new(pick(at)?.widgets.first()?.id.clone()).into(),
    })
}

fn open(name: &str) -> Document {
    editable(&fixture(&format!("forms/{name}"))).with_appearances(AnnotationAppearances)
}

fn saved(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_incremental(&mut out, &SaveOptions::new()).unwrap();
    out
}

/// Applies the steps that the document accepts; how many that was.
fn run(doc: &mut Document, steps: &[Step]) -> usize {
    let mut applied = 0;
    for (n, s) in steps.iter().enumerate() {
        if let Some(op) = op(doc, *s, n)
            && doc.apply_all(Origin::Local, [op]).is_ok()
        {
            applied += 1;
        }
    }
    applied
}

fn check(name: &str, steps: &[Step]) -> Result<(), TestCaseError> {
    let base = fixture(&format!("forms/{name}"));
    let mut doc = open(name);
    let applied = run(&mut doc, steps);
    // The same steps in a second document, saved: what the first must save again after undoing
    // and redoing them (a save stamps the document, so the first is not saved before).
    let mut twin = open(name);
    run(&mut twin, steps);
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
    for name in ["nested-names.pdf", "fields.pdf", "actions.pdf"] {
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
