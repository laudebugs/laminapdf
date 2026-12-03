//! `MarkRedaction` (E12 plan §2): the `Redact` annotation it writes, the outline it draws, the
//! text it never copies, and the edits a mark takes through `UpdateAnnot`, `SetReviewState` and
//! `DeleteAnnot`.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{classic_with_root, fixture, open, stream_body};
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{AnnotId, PageId, StateModel, UserSpacePoint, UserSpaceRect};
use laminapdf_ops::{
    AddAnnot, AddReply, AnnotSpec, AnnotSpecPatch, Applied, DeleteAnnot, Document, FlattenAnnots, FlattenIntent,
    MarkRedaction, ModificationClass, Op, Origin, Redact, RedactArea, RedactLook, RedactPatch, ReviewState, Rgb,
    SetReviewState, UpdateAnnot, flatten_candidates,
};

fn doc() -> Document {
    open(&fixture("golden/examples/hello.pdf")).with_appearances(AnnotationAppearances)
}

fn apply(doc: &mut Document, op: impl Into<Op>) -> Applied {
    doc.apply_all(Origin::Local, [op.into()]).unwrap()
}

fn refused(doc: &mut Document, op: impl Into<Op>) -> &'static str {
    doc.apply_all(Origin::Local, [op.into()]).unwrap_err().code()
}

fn page(doc: &Document) -> PageId {
    doc.pages().unwrap().get(0).unwrap().id().clone()
}

fn dict(doc: &Document, r: ObjRef) -> Dict {
    doc.resolve(r).unwrap().as_dict().unwrap().clone()
}

fn obj(id: &AnnotId) -> ObjRef {
    id.as_lamina_id().obj_ref().unwrap()
}

fn p(x: f64, y: f64) -> UserSpacePoint {
    UserSpacePoint::new(x, y)
}

fn line() -> [UserSpacePoint; 4] {
    [p(72.0, 714.0), p(180.0, 714.0), p(72.0, 700.0), p(180.0, 700.0)]
}

fn mark(doc: &mut Document, area: RedactArea, look: RedactLook) -> AnnotId {
    let page = page(doc);
    apply(doc, MarkRedaction::new(page, area).with_look(look))
        .created_annotations
        .pop()
        .unwrap()
}

fn numbers(value: Option<&Object>) -> Vec<f64> {
    value
        .and_then(Object::as_array)
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

fn string(value: Option<&Object>) -> Option<Vec<u8>> {
    match value {
        Some(Object::String(s)) => Some(s.bytes.clone()),
        _ => None,
    }
}

fn appearance(doc: &Document, annot: &Dict) -> String {
    let ap = annot.get("AP").and_then(Object::as_dict).unwrap();
    let form = doc.resolve(ap.get("N").and_then(Object::as_ref).unwrap()).unwrap();
    let Object::Stream(stream) = &*form else {
        panic!("the appearance is a stream")
    };
    String::from_utf8(doc.cos().decode_stream(stream).unwrap()).unwrap()
}

#[test]
fn a_text_mark_writes_its_quads_and_look_and_no_text() {
    let mut doc = doc();
    let look = RedactLook::new(Rgb::new(255, 255, 255)).with_overlay_text("Redacted", true);
    let id = mark(&mut doc, RedactArea::text(vec![line()]), look);
    let annot = dict(&doc, obj(&id));
    let keys: Vec<&[u8]> = annot.iter().map(|(k, _)| k.as_bytes()).collect();
    assert_eq!(
        (
            annot.get_name("Subtype"),
            numbers(annot.get("QuadPoints")),
            numbers(annot.get("Rect")),
            numbers(annot.get("IC")),
            string(annot.get("OverlayText")),
            annot.get("Repeat").cloned(),
            string(annot.get("DA")),
            numbers(annot.get("C")),
        ),
        (
            Some(b"Redact".as_slice()),
            vec![72.0, 714.0, 180.0, 714.0, 72.0, 700.0, 180.0, 700.0],
            vec![72.0, 700.0, 180.0, 714.0],
            vec![1.0, 1.0, 1.0],
            Some(b"Redacted".to_vec()),
            Some(Object::Bool(true)),
            Some(b"/Helv 0 Tf 0 g".to_vec()),
            vec![1.0, 0.0, 0.0],
        )
    );
    assert!(
        !keys.contains(&b"Contents".as_slice()) && !keys.contains(&b"RO".as_slice()),
        "{keys:?}"
    );
}

#[test]
fn the_appearance_draws_the_outline_only() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    let annot = dict(&doc, obj(&id));
    let drawn = appearance(&doc, &annot);
    // A stroke and nothing filled: the text under it stays readable until applied.
    assert!(
        drawn.ends_with('S') && !drawn.contains(" f") && !drawn.contains("\nf"),
        "{drawn}"
    );
}

#[test]
fn an_area_mark_keeps_its_rect_as_its_area_and_writes_no_quads() {
    let mut doc = doc();
    let rect = UserSpaceRect::from_corners(100.0, 300.0, 300.0, 400.0);
    let id = mark(&mut doc, RedactArea::area(rect), RedactLook::default());
    let annot = dict(&doc, obj(&id));
    assert_eq!(
        (
            numbers(annot.get("Rect")),
            annot.get("QuadPoints").is_none(),
            numbers(annot.get("IC")),
            string(annot.get("DA")),
        ),
        (
            vec![100.0, 300.0, 300.0, 400.0],
            true,
            vec![0.0, 0.0, 0.0],
            Some(b"/Helv 0 Tf 1 g".to_vec())
        )
    );
    assert_eq!(
        AnnotSpec::from_entries(&annot),
        Some(AnnotSpec::Redact(Redact::new(
            RedactArea::area(rect),
            RedactLook::default()
        )))
    );
}

#[test]
fn marking_is_an_annotation_change_that_saves_incrementally() {
    let op = Op::from(MarkRedaction::new(page(&doc()), RedactArea::text(vec![line()])));
    assert_eq!(
        (op.class(), op.requires_rewrite(), op.annot_right()),
        (
            ModificationClass::Annotation,
            false,
            Some(laminapdf_ops::AnnotRight::Create)
        )
    );
}

#[test]
fn a_mark_without_geometry_or_with_an_empty_area_is_refused() {
    let mut doc = doc();
    let page = page(&doc);
    let empty = UserSpaceRect::from_corners(10.0, 10.0, 10.0, 50.0);
    let long = RedactLook::default().with_overlay_text("x".repeat(257), false);
    assert_eq!(
        [
            refused(&mut doc, MarkRedaction::new(page.clone(), RedactArea::text(Vec::new()))),
            refused(&mut doc, MarkRedaction::new(page.clone(), RedactArea::area(empty))),
            refused(
                &mut doc,
                MarkRedaction::new(page, RedactArea::text(vec![line()])).with_look(long)
            ),
        ],
        ["invalid-op"; 3]
    );
}

#[test]
fn add_annot_refuses_a_redaction_mark_whose_contents_could_carry_the_text() {
    let mut doc = doc();
    let page = page(&doc);
    let spec = AnnotSpec::Redact(Redact::new(RedactArea::text(vec![line()]), RedactLook::default()));
    assert_eq!(refused(&mut doc, AddAnnot::new(page, spec)), "invalid-op");
}

#[test]
fn a_patch_changes_the_look_and_keeps_the_area() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    let mut update = UpdateAnnot::new(id.clone());
    let mut patch = RedactPatch::default();
    patch.fill = Some(Rgb::new(255, 255, 255));
    patch.overlay_text = Some(Some("(b)(6)".to_owned()));
    update.spec = Some(AnnotSpecPatch::Redact(patch));
    apply(&mut doc, update);
    let annot = dict(&doc, obj(&id));
    assert_eq!(
        AnnotSpec::from_entries(&annot),
        Some(AnnotSpec::Redact(Redact::new(
            RedactArea::text(vec![line()]),
            RedactLook::new(Rgb::new(255, 255, 255)).with_overlay_text("(b)(6)", false)
        )))
    );
}

#[test]
fn a_mark_refuses_contents() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    let mut update = UpdateAnnot::new(id);
    update.contents = Some(Some("John Smith".to_owned()));
    assert_eq!(refused(&mut doc, update), "invalid-op");
}

#[test]
fn review_states_accept_and_reject_a_mark_and_delete_removes_it() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    let latest = |doc: &Document| {
        let threads = doc.comment_threads().unwrap();
        let thread = threads.iter().find(|t| t.comment.id == id)?;
        thread
            .latest_state(&StateModel::Review)
            .and_then(|a| a.state.clone())
            .map(|s| s.state)
    };
    assert_eq!(latest(&doc), None);
    apply(&mut doc, SetReviewState::new(id.clone(), ReviewState::Accepted));
    assert_eq!(latest(&doc).as_deref(), Some("Accepted"));
    apply(&mut doc, SetReviewState::new(id.clone(), ReviewState::Rejected));
    assert_eq!(latest(&doc).as_deref(), Some("Rejected"));
    apply(&mut doc, DeleteAnnot::new(id.clone()));
    let annots = doc.annotation_links(&doc.pages().unwrap().get(0).unwrap()).unwrap();
    assert!(annots.is_empty(), "the mark and its states are gone: {annots:?}");
}

#[test]
fn the_op_reads_and_writes_its_wire_form() {
    let json = r##"{"op":"markRedaction","args":{"page":"p3.0","area":{"type":"area","rect":{"x0":72.0,"y0":700.0,"x1":200.0,"y1":714.0}},"look":{"fill":"#000000","overlayText":"Redacted","repeat":false}}}"##;
    let op: Op = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&op).unwrap(), json);
    let unknown = json.replace("\"repeat\":false", "\"repeat\":false,\"contents\":\"x\"");
    assert!(serde_json::from_str::<Op>(&unknown).is_err());
}

#[test]
fn flattening_leaves_marks_out_and_refuses_one_named() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    assert_eq!(flatten_candidates(&doc, None).unwrap(), Vec::<AnnotId>::new());
    assert_eq!(
        refused(&mut doc, FlattenAnnots::new(vec![id], FlattenIntent::Print)),
        "invalid-op"
    );
}

#[test]
fn a_mark_refuses_a_subject_and_replies() {
    let mut doc = doc();
    let id = mark(&mut doc, RedactArea::text(vec![line()]), RedactLook::default());
    let mut update = UpdateAnnot::new(id.clone());
    update.subject = Some(Some("John Smith".to_owned()));
    assert_eq!(
        [
            refused(&mut doc, update),
            refused(&mut doc, AddReply::new(id, "John Smith is the tenant")),
        ],
        ["invalid-op"; 2]
    );
}

/// A page with a square comment and two marks another tool tied to it: one grouped with it
/// (`/RT /Group`), one replying to it. Objects: square 5, group mark 6, reply mark 7.
fn tied_marks() -> Document {
    let content = String::from_utf8(stream_body("", b"BT /F1 12 Tf 72 700 Td (SECRET Osei) Tj ET")).unwrap();
    open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [5 0 R 6 0 R 7 0 R] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
            &content,
            "<< /Type /Annot /Subtype /Square /NM (sq) /Rect [10 10 50 50] /C [1 0 0] >>",
            "<< /Type /Annot /Subtype /Redact /Rect [72 695 120 712] /IRT 5 0 R /RT /Group >>",
            "<< /Type /Annot /Subtype /Redact /Rect [120 695 200 712] /IRT 5 0 R >>",
        ],
        "",
    ))
    .with_appearances(AnnotationAppearances)
}

#[test]
fn a_mark_tied_to_another_comment_is_listed_and_never_taken_with_it() {
    let mut doc = tied_marks();
    let square: AnnotId = "a5.0".parse().unwrap();
    let marks: Vec<String> = laminapdf_ops::redaction_marks(&doc)
        .unwrap()
        .iter()
        .map(|m| m.id.to_string())
        .collect();
    assert_eq!(marks, ["a6.0", "a7.0"]);
    assert_eq!(flatten_candidates(&doc, None).unwrap(), Vec::<AnnotId>::new());
    assert_eq!(
        [
            refused(&mut doc, FlattenAnnots::new(vec![square.clone()], FlattenIntent::View)),
            refused(&mut doc, DeleteAnnot::new(square)),
        ],
        ["invalid-op"; 2]
    );
}
