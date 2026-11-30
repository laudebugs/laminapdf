//! Property test (ADR 0018 tier 5) for signature fields (E9f, ADR 0006 §3): over random sequences
//! of creating visible and invisible signature fields (with and without a lock and seed values),
//! setting and removing a signature field's lock and seed values, renaming it and deleting it,
//! each its own transaction, undoing every step leaves the overlay empty and the next save
//! byte-identical to the base; redoing every step saves the bytes the applied document saved. An
//! op the document refuses is skipped. Seed fixed (`SEED`) so failures reproduce.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::{ModeSaves as _, editable};
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{FieldKind, UserSpaceRect};
use laminapdf_ops::{
    CreateField, DeleteField, Document, FieldSpec, LockSpec, Op, Origin, RenameField, SeedValue, UpdateFieldDef,
    WidgetSpec,
};
use laminapdf_save::SaveOptions;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const SEED: u64 = 0xe9f_51a7;

/// What a step does; `.0` picks the signature field the form has then.
#[derive(Debug, Clone, Copy)]
enum Step {
    CreateVisible(bool),
    CreateInvisible(bool),
    SetLock(usize),
    RemoveLock(usize),
    SetSeed(usize),
    RemoveSeed(usize),
    Rename(usize),
    Delete(usize),
}

fn step() -> impl Strategy<Value = Step> {
    (0usize..8, 0usize..8, any::<bool>()).prop_map(|(kind, at, locked)| match kind {
        0 => Step::CreateVisible(locked),
        1 => Step::CreateInvisible(locked),
        2 => Step::SetLock(at),
        3 => Step::RemoveLock(at),
        4 => Step::SetSeed(at),
        5 => Step::RemoveSeed(at),
        6 => Step::Rename(at),
        _ => Step::Delete(at),
    })
}

fn op(doc: &Document, step: Step, n: usize) -> Option<Op> {
    let form = doc.form().unwrap();
    let signatures: Vec<_> = form.fields.iter().filter(|f| f.kind == FieldKind::Signature).collect();
    let pick = |at: usize| signatures.get(at % signatures.len().max(1)).copied();
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let y = 40.0 + 20.0 * f64::from(u32::try_from(n).unwrap());
    let visible = UserSpaceRect::from_corners(30.0, y, 230.0, y + 16.0);
    let hidden = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let spec = |locked: bool| FieldSpec::Signature {
        lock: locked.then(|| LockSpec::include(["name", "address.street"]).certifying(2)),
        seed: locked.then(|| SeedValue::new().with_reasons(["a", "b"]).with_mdp(2)),
    };
    Some(match step {
        Step::CreateVisible(locked) => {
            CreateField::new(format!("sig{n}"), spec(locked), vec![WidgetSpec::new(page, visible)]).into()
        }
        Step::CreateInvisible(locked) => {
            CreateField::new(format!("sig{n}"), spec(locked), vec![WidgetSpec::new(page, hidden)]).into()
        }
        Step::SetLock(at) => UpdateFieldDef::new(pick(at)?.id.clone())
            .with_lock(Some(LockSpec::exclude([format!("f{n}")])))
            .into(),
        Step::RemoveLock(at) => UpdateFieldDef::new(pick(at)?.id.clone()).with_lock(None).into(),
        Step::SetSeed(at) => UpdateFieldDef::new(pick(at)?.id.clone())
            .with_seed(Some(SeedValue::new().with_filter("Adobe.PPKLite")))
            .into(),
        Step::RemoveSeed(at) => UpdateFieldDef::new(pick(at)?.id.clone()).with_seed(None).into(),
        Step::Rename(at) => RenameField::new(pick(at)?.id.clone(), format!("renamed{n}")).into(),
        Step::Delete(at) => DeleteField::new(pick(at)?.id.clone()).into(),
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
    for name in ["blank-page.pdf", "fields.pdf", "nested-names.pdf"] {
        eprintln!("proptest seed: {SEED:#x}");
        let mut runner = TestRunner::new(Config {
            cases: 24,
            rng_seed: RngSeed::Fixed(SEED),
            failure_persistence: None,
            ..Config::default()
        });
        let steps = proptest::collection::vec(step(), 1..7);
        let result = runner.run(&steps, |steps| check(name, &steps));
        assert!(result.is_ok(), "{name}: {result:?}");
    }
}
