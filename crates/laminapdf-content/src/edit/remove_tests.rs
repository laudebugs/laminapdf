use laminapdf_cos::Limits;

use super::super::{ContentOps, ContentOwner, EncodedPart, NotEditable, ShownGlyph};
use super::Removal;
use crate::state::GraphicsState;

/// An IR of `content` whose objects start in `state`, as a recorder leaves them.
fn ir_in(content: &[u8], state: &GraphicsState) -> ContentOps {
    let owner = ContentOwner::Page("p3.0".parse().unwrap());
    let mut ops = ContentOps::from_parts(owner, vec![(None, content.to_vec())], &Limits::default()).unwrap();
    for object in &mut ops.objects {
        object.state = Some(Box::new(state.clone()));
        object.end_state = Some(Box::new(state.clone()));
    }
    ops
}

/// The text state `BT /F1 10 Tf` leaves: what a recorder notes for an object after it.
fn ten_point() -> GraphicsState {
    let mut state = GraphicsState::default();
    state.text.font_size = 10.0;
    state
}

fn written(ops: &ContentOps) -> String {
    let encoded = ops.encode_every_part();
    let parts: Vec<&[u8]> = encoded.parts.iter().filter_map(EncodedPart::bytes).collect();
    String::from_utf8(parts.join(&b'\n')).unwrap()
}

fn glyphs(text: &str) -> Vec<ShownGlyph> {
    text.bytes()
        .map(|b| ShownGlyph::new(u32::from(b), 1, 500.0, b == b' '))
        .collect()
}

fn objects(ops: &ContentOps, ordinals: &[usize]) -> Removal {
    let mut removal = Removal::new();
    removal.objects = ordinals.iter().map(|&i| ops.objects()[i].id()).collect();
    removal
}

#[test]
fn many_objects_go_in_one_call_and_leave_their_state_behind() {
    let mut ops = ir_in(
        b"BT /F1 10 Tf (A) Tj ET 0 0 1 1 re f BT (B) Tj ET 1 0 0 rg 2 2 3 3 re f",
        &GraphicsState::default(),
    );
    let removal = objects(&ops, &[0, 1, 3]);
    assert_eq!(ops.remove_content(&removal), Vec::new());
    assert_eq!(written(&ops), "/F1 10 Tf\n n\n BT (B) Tj ET 1 0 0 rg n\n");
    assert_eq!(ops.objects().len(), 1);
}

#[test]
fn a_named_sequence_goes_with_its_contents_and_one_that_holds_only_a_removed_object_too() {
    let mut ops = ir_in(
        b"/OC /L BDC 0 0 1 1 re f 0 0 2 2 re f EMC /P <</MCID 0>> BDC 0 0 3 3 re f EMC 0 0 4 4 re f",
        &GraphicsState::default(),
    );
    let mut removal = objects(&ops, &[0, 1, 2]);
    removal.sequences.insert(0);
    assert_eq!(ops.remove_content(&removal), Vec::new());
    assert_eq!(written(&ops), " n\n n\n  n\n 0 0 4 4 re f");
    assert_eq!(ops.marked().len(), 0);
}

#[test]
fn a_sequence_not_named_keeps_its_operators_around_what_stays() {
    let mut ops = ir_in(b"/OC /L BDC 0 0 1 1 re f 0 0 2 2 re f EMC", &GraphicsState::default());
    assert_eq!(ops.remove_content(&objects(&ops, &[0])), Vec::new());
    assert_eq!(written(&ops), "/OC /L BDC n\n 0 0 2 2 re f EMC");
    assert_eq!(ops.marked().len(), 1);
}

#[test]
fn glyphs_that_go_become_numbers_as_wide_as_their_advance() {
    let mut state = ten_point();
    state.text.char_spacing = 1.0;
    let mut ops = ir_in(b"BT (AB) Tj (CD) Tj ET", &state);
    let id = ops.objects()[0].id();
    let mut removal = Removal::new();
    removal
        .glyphs
        .insert(id, (glyphs("ABCD"), vec![true, false, false, false]));
    assert_eq!(ops.remove_content(&removal), Vec::new());
    // A is 500/1000 × 10 points plus 1 point of character spacing: 6 points, -600 thousandths.
    assert_eq!(written(&ops), "BT\n[-600 (B)] TJ\n(CD) Tj\nET\n");
}

#[test]
fn a_line_moving_show_keeps_its_move_and_numbers_merge() {
    let mut ops = ir_in(b"BT [(A) -100 (B)] TJ (CD) ' ET", &ten_point());
    let id = ops.objects()[0].id();
    let mut removal = Removal::new();
    removal
        .glyphs
        .insert(id, (glyphs("ABCD"), vec![true, true, false, true]));
    assert_eq!(ops.remove_content(&removal), Vec::new());
    assert_eq!(written(&ops), "BT\n[-1100] TJ\nT*\n[(C) -500] TJ\nET\n");
}

#[test]
fn marked_content_inside_a_text_object_goes_when_named() {
    let mut ops = ir_in(b"BT /OC /L BDC (A) Tj EMC (B) Tj ET", &ten_point());
    let id = ops.objects()[0].id();
    let mut removal = Removal::new();
    removal.glyphs.insert(id, (glyphs("AB"), vec![true, false]));
    removal.sequences.insert(0);
    assert_eq!(ops.remove_content(&removal), Vec::new());
    assert_eq!(written(&ops), "BT\n[-500] TJ\n(B) Tj\nET\n");
    assert_eq!(ops.marked().len(), 0);
}

#[test]
fn what_clips_or_does_not_match_stays_and_is_named() {
    let mut ops = ir_in(b"0 0 1 1 re W n BT (AB) Tj ET BT (C) Tj ET", &ten_point());
    let ids: Vec<_> = ops.objects().iter().map(super::super::ContentObject::id).collect();
    let mut removal = objects(&ops, &[0]);
    removal.glyphs.insert(ids[1], (glyphs("A"), vec![true]));
    removal.glyphs.insert(ids[2], (glyphs("X"), vec![true]));
    let refused = ops.remove_content(&removal);
    assert_eq!(
        refused,
        [
            (ids[0], NotEditable::ClippingPath),
            (ids[1], NotEditable::ContentUnreadable),
            (ids[2], NotEditable::ContentUnreadable)
        ]
    );
    assert_eq!(written(&ops), "0 0 1 1 re W n BT (AB) Tj ET BT (C) Tj ET");
}

#[test]
fn text_at_size_zero_has_no_number_for_its_advance() {
    let mut ops = ir_in(b"BT (A) Tj ET", &GraphicsState::default());
    let id = ops.objects()[0].id();
    let mut removal = Removal::new();
    removal.glyphs.insert(id, (glyphs("A"), vec![true]));
    assert_eq!(ops.remove_content(&removal), [(id, NotEditable::ContentUnreadable)]);
}

#[test]
fn a_named_sequence_inside_an_object_that_stays_keeps_its_operators() {
    let mut ops = ir_in(b"BT /OC /L BDC (A) Tj EMC ET", &ten_point());
    let mut removal = Removal::new();
    removal.sequences.insert(0);
    assert_eq!(ops.remove_content(&removal), Vec::new());
    assert_eq!(written(&ops), "BT /OC /L BDC (A) Tj EMC ET");
}

#[test]
fn operators_outside_objects_go_and_a_painting_one_becomes_n() {
    let mut ops = ir_in(
        b"0 0 1 1 re /OC /L BDC f (S) Tj /X <</K (v)>> DP EMC",
        &GraphicsState::default(),
    );
    let indices: Vec<usize> = ops
        .operators()
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o.operator().keyword(), b"f" | b"Tj" | b"DP"))
        .map(|(i, _)| i)
        .collect();
    let mut removal = Removal::new();
    removal.operators = indices.into_iter().collect();
    removal.sequences.insert(0);
    assert_eq!(ops.remove_content(&removal), Vec::new());
    let out = written(&ops);
    assert!(
        !out.contains("Tj") && !out.contains("DP") && !out.contains("BDC") && out.contains('n'),
        "{out}"
    );
}
