#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_cos::Limits;

use super::super::{ContentOps, ContentOwner, EncodedPart, Removal, ShownGlyph};
use super::PlacedText;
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

fn placed(ops: &ContentOps, object: usize, text: &PlacedText) -> Removal {
    let mut removal = Removal::new();
    removal.placed.insert(ops.objects()[object].id(), text.clone());
    removal
}

#[test]
fn each_glyph_is_drawn_at_its_target_and_nothing_that_spaced_it_stays() {
    let mut ops = ir_in(b"BT 2 Tc 3 Tw 100 700 Td [(a) -300 (b)] TJ (c) Tj ET", &ten_point());
    // "a" stays, "b" goes, "c" moves to 120.
    let text = PlacedText::new(glyphs("abc"), vec![Some([100.0, 700.0]), None, Some([120.0, 700.0])]);
    assert_eq!(ops.remove_content(&placed(&ops, 0, &text)), Vec::new());
    assert_eq!(
        written(&ops),
        "BT\n1 0 0 1 100 700 Tm\n<61> Tj\n1 0 0 1 120 700 Tm\n<63> Tj\nET\n"
    );
}

#[test]
fn glyphs_at_their_natural_advance_share_one_string() {
    let mut ops = ir_in(b"BT 100 700 Td (ab) Tj ET", &ten_point());
    // At 10 points a 500-wide glyph advances 5.
    let text = PlacedText::new(glyphs("ab"), vec![Some([50.0, 600.0]), Some([55.0, 600.0])]);
    assert_eq!(ops.remove_content(&placed(&ops, 0, &text)), Vec::new());
    assert_eq!(written(&ops), "BT\n1 0 0 1 50 600 Tm\n<6162> Tj\nET\n");
}

#[test]
fn inherited_spacing_is_set_to_zero_and_later_text_sets_its_own_again() {
    let mut state = ten_point();
    state.text.word_spacing = 4.0;
    let mut ops = ir_in(b"BT (a) Tj ET BT (b) Tj ET", &state);
    let text = PlacedText::new(glyphs("a"), vec![Some([1.0, 2.0])]);
    assert_eq!(ops.remove_content(&placed(&ops, 0, &text)), Vec::new());
    assert_eq!(
        written(&ops),
        "BT\n0 Tc\n0 Tw\n1 0 0 1 1 2 Tm\n<61> Tj\nET\n BT\n0 Tc\n4 Tw\n(b) Tj\nET\n"
    );
}

#[test]
fn an_emptied_object_loses_every_show_and_the_leading_of_a_td_stays() {
    let mut ops = ir_in(b"BT /F1 10 Tf 0 -12 TD (secret) Tj ET", &ten_point());
    assert_eq!(ops.remove_content(&placed(&ops, 0, &PlacedText::emptied())), Vec::new());
    assert_eq!(written(&ops), "BT\n/F1 10 Tf\n12 TL\nET\n");
}

#[test]
fn natural_advances_leave_out_the_spacing() {
    let ops = ir_in(b"BT 2 Tc 5 Tw 50 Tz ( a) Tj ET", &ten_point());
    let id = ops.objects()[0].id();
    // 500/1000 × 10 × 0.5, with no Tc or Tw.
    assert_eq!(
        ops.natural_advances(id, &glyphs(" a")).unwrap(),
        vec![[2.5, 0.0], [2.5, 0.0]]
    );
}
