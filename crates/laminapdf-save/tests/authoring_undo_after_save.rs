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

/// `hello.pdf` with a text field `t` at 72, 600 and then moved a point to the right.
fn with_moved_field() -> Document {
    let mut doc = editable(&fixture("corpus/hello.pdf")).with_appearances(AnnotationAppearances);
    let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
    let rect = UserSpaceRect::from_corners(72.0, 600.0, 288.0, 618.0);
    let made = CreateField::new("t", FieldSpec::text(), vec![WidgetSpec::new(page, rect)]);
    doc.apply_all(Origin::Local, [made.into()]).unwrap();
    let widget = doc.form().unwrap().field_named("t").unwrap().widgets[0].id.clone();
    let moved = UserSpaceRect::from_corners(73.0, 600.0, 289.0, 618.0);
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
    let mut copy = Vec::new();
    doc.save_copy(&mut copy, &SaveOptions::new()).unwrap();
    doc.adopt_copy(copy.into(), false).unwrap();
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
