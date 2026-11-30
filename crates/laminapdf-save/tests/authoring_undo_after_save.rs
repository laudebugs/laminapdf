//! Undoing a field's move after a save restores it: the save rebases the document onto the file it
//! wrote, and the undo record still finds the values it recorded (ADR 0006 §4).
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::UserSpaceRect;
use laminapdf_ops::{CreateField, Document, FieldSpec, MoveWidget, Origin, UndoOutcome, WidgetSpec};
use laminapdf_save::{Save, SaveOptions};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

/// `hello.pdf` with a text field `t` at 72, 600 and then moved a point to the right.
fn with_moved_field() -> Document {
    with_field_moved_to([73.0, 600.0, 289.0, 618.0])
}

/// `hello.pdf` with a text field `t` at 72, 600 and then moved to `to`.
fn with_field_moved_to(to: [f64; 4]) -> Document {
    let mut doc = editable(&fixture("corpus/hello.pdf")).with_appearances(AnnotationAppearances);
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let rect = UserSpaceRect::from_corners(72.0, 600.0, 288.0, 618.0);
    let made = CreateField::new("t", FieldSpec::text(), vec![WidgetSpec::new(page, rect)]);
    doc.apply_all(Origin::Local, [made.into()]).unwrap();
    let widget = doc.form().unwrap().field_named("t").unwrap().widgets[0].id.clone();
    let moved = UserSpaceRect::from_corners(to[0], to[1], to[2], to[3]);
    doc.apply_all(Origin::Local, [MoveWidget::new(widget, moved).into()])
        .unwrap();
    doc
}

/// The first widget's rectangle as the form reads it.
fn rect_of(doc: &Document) -> [f64; 4] {
    let form = doc.form().unwrap();
    let w = &form.field_named("t").unwrap().widgets[0];
    let r = w.rect.unwrap();
    [r.x0, r.y0, r.x1, r.y1]
}

#[test]
fn a_move_undone_after_a_save_is_undone_whole() {
    let mut doc = with_moved_field();
    saved(&mut doc);
    let reverted = doc.undo().unwrap().unwrap();
    assert_eq!(reverted.outcome, UndoOutcome::Applied);
    assert_eq!(rect_of(&doc), [72.0, 600.0, 288.0, 618.0]);
    // And redone: the move is back.
    let redone = doc.redo().unwrap().unwrap();
    assert_eq!(redone.outcome, UndoOutcome::Applied);
    assert_eq!(rect_of(&doc), [73.0, 600.0, 289.0, 618.0]);
}

#[test]
fn a_move_undone_without_a_save_is_undone_whole() {
    let mut doc = with_moved_field();
    let reverted = doc.undo().unwrap().unwrap();
    assert_eq!(reverted.outcome, UndoOutcome::Applied);
    assert_eq!(rect_of(&doc), [72.0, 600.0, 288.0, 618.0]);
}

/// Saves a copy and adopts it, as a shell's save does.
fn saved(doc: &mut Document) {
    let mut copy = Vec::new();
    doc.save_copy(&mut copy, &SaveOptions::new()).unwrap();
    doc.adopt_copy(copy.into(), false).unwrap();
}

/// Whether `a` and `b` agree to the six decimals a file keeps.
fn written_alike(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 2e-6)
}

#[test]
fn a_fractional_move_is_undone_whole_after_a_save() {
    // Fractions the writer rounds, one it writes as 0, and a whole real it writes as an integer.
    for to in [
        [73.123_456_7, 600.000_000_1, 289.123_456_7, 618.333_333_3],
        [1e-7, 1e-7, 216.000_000_1, 18.0],
        [1e15, 600.0, 1e15 + 216.0, 618.0],
    ] {
        let mut doc = with_field_moved_to(to);
        saved(&mut doc);
        let undone = doc.undo().unwrap().unwrap();
        assert_eq!(
            (undone.outcome, rect_of(&doc)),
            (UndoOutcome::Applied, [72.0, 600.0, 288.0, 618.0]),
            "{to:?}"
        );
        let redone = doc.redo().unwrap().unwrap();
        assert_eq!(redone.outcome, UndoOutcome::Applied, "{to:?}");
        assert!(written_alike(rect_of(&doc), to), "{to:?} {:?}", rect_of(&doc));
    }
}

#[test]
fn a_move_undone_after_two_saves_is_undone_whole() {
    let mut doc = with_moved_field();
    saved(&mut doc);
    saved(&mut doc);
    assert_eq!(doc.undo().unwrap().unwrap().outcome, UndoOutcome::Applied);
    assert_eq!(rect_of(&doc), [72.0, 600.0, 288.0, 618.0]);
}

proptest! {
    #![proptest_config(Config { cases: 48, rng_seed: RngSeed::Fixed(0x00d0_5a7e), ..Config::default() })]

    /// Over random moves with random fractions, save, undo and redo restore the field whole.
    #[test]
    fn a_save_never_makes_an_undo_partial(
        x in 0.0f64..1e6, y in 0.0f64..1e6, w in 1.0f64..1e4, h in 1.0f64..1e4, frac in any::<bool>(),
    ) {
        let (x, y) = if frac { (x, y) } else { (x.floor(), y.floor()) };
        let to = [x, y, x + w, y + h];
        let mut doc = with_field_moved_to(to);
        saved(&mut doc);
        let undone = doc.undo().unwrap().unwrap();
        prop_assert_eq!(undone.outcome, UndoOutcome::Applied);
        prop_assert!(written_alike(rect_of(&doc), [72.0, 600.0, 288.0, 618.0]));
        let redone = doc.redo().unwrap().unwrap();
        prop_assert_eq!(redone.outcome, UndoOutcome::Applied);
        prop_assert!(written_alike(rect_of(&doc), to));
    }
}
