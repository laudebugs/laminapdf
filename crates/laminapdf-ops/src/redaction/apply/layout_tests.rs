#![allow(
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "tests: a panic is a test failure, and the layouts compared are computed the same way"
)]

use super::*;

/// A glyph `text` (one character) at `x` on the baseline y = 700, `width` wide at its natural
/// advance, `drawn` wide as the file spaced it, 10 points high.
fn glyph(index: usize, ch: char, x: f64, width: f64, drawn: f64, fate: Fate) -> LineGlyph {
    LineGlyph {
        index,
        origin: [x, 700.0],
        advance: [drawn, 0.0],
        natural: width,
        size: 10.0,
        space: ch.is_whitespace(),
        fate,
        visible: true,
    }
}

/// `before`, then `name` (removed), then `after`, every glyph 5 wide, spaces drawn `space` wide
/// (word spacing), from x = 100.
fn line(before: &str, name: &str, after: &str, space: f64) -> Vec<LineGlyph> {
    let mut out = Vec::new();
    let mut x = 100.0;
    for (fate, part) in [(Fate::Kept, before), (Fate::Removed, name), (Fate::Kept, after)] {
        for ch in part.chars() {
            let drawn = if ch == ' ' { space } else { 5.0 };
            out.push(glyph(out.len(), ch, x, 5.0, drawn, fate));
            x += drawn;
        }
    }
    out
}

/// The kept glyphs' new origins, and the gaps, of a one-segment line.
fn laid(glyphs: Vec<LineGlyph>, anchor: Anchor) -> (Vec<V>, Vec<(f64, f64)>) {
    let axes = Axes::of(&glyphs).unwrap_or_else(|| panic!("no axes"));
    let segments = segments(&axes, glyphs);
    assert_eq!(segments.len(), 1);
    let laid = lay_out(&axes, &segments[0], anchor);
    (
        laid.targets.iter().map(|(_, p)| *p).collect(),
        // Along the line from its first glyph: as page x, so lines that start apart compare.
        laid.gaps
            .iter()
            .map(|g| (axes.at(g.from, 0.0)[0], axes.at(g.to, 0.0)[0]))
            .collect(),
    )
}

#[test]
fn a_left_aligned_line_lays_out_the_same_whatever_the_name_s_width() {
    let a = laid(line("Name: ", "Jo", " born", 5.0), Anchor::Start);
    let b = laid(line("Name: ", "Bartholomew", " born", 5.0), Anchor::Start);
    assert_eq!(a, b);
    // The gap is 2 em (20) from where the name started.
    assert_eq!(a.1, vec![(130.0, 150.0)]);
}

#[test]
fn a_justified_line_goes_ragged_so_word_spacing_tells_nothing() {
    // Justified to the same width: the shorter name has wider spaces.
    let a = laid(line("Name: ", "Jo", " born here", 9.5), Anchor::Start);
    let b = laid(line("Name: ", "Bartholomew", " born here", 5.0), Anchor::Start);
    assert_eq!(a, b);
}

#[test]
fn a_right_aligned_line_keeps_its_right_edge() {
    // Each variant ends at 400: its start is 400 less its width.
    let shift = |mut glyphs: Vec<LineGlyph>| {
        let width: f64 = glyphs.iter().map(|g| g.advance[0]).sum();
        for g in &mut glyphs {
            g.origin[0] += 300.0 - width;
        }
        glyphs
    };
    let a = laid(shift(line("Ref ", "Jo", " ok", 5.0)), Anchor::End);
    let b = laid(shift(line("Ref ", "Bartholomew", " ok", 5.0)), Anchor::End);
    assert_eq!(a, b);
    let last = a.0.last().copied().unwrap_or_default();
    assert_eq!(last[0] + 5.0, 400.0);
}

#[test]
fn a_centred_line_keeps_its_middle() {
    let centre = |mut glyphs: Vec<LineGlyph>| {
        let width: f64 = glyphs.iter().map(|g| g.advance[0]).sum();
        for g in &mut glyphs {
            g.origin[0] += 200.0 - width / 2.0;
        }
        glyphs
    };
    let a = laid(centre(line("To ", "Jo", " now", 5.0)), Anchor::Middle);
    let b = laid(centre(line("To ", "Bartholomew", " now", 5.0)), Anchor::Middle);
    assert_eq!(a, b);
}

#[test]
fn two_removed_words_make_one_gap() {
    let mut glyphs = line("Dear ", "John", " ", 5.0);
    let x = glyphs.last().map_or(0.0, |g| g.origin[0] + 5.0);
    for (k, ch) in "Smith".chars().enumerate() {
        glyphs.push(glyph(
            glyphs.len(),
            ch,
            x + 5.0 * f64::from(u32::try_from(k).unwrap_or(0)),
            5.0,
            5.0,
            Fate::Removed,
        ));
    }
    let (_, gaps) = laid(glyphs, Anchor::Start);
    assert_eq!(gaps.len(), 1);
}

#[test]
fn a_word_space_written_as_a_jump_becomes_a_quarter_em() {
    // "ab" then "cd" 7 points further on than "b" ends, no space glyph between.
    let glyphs = vec![
        glyph(0, 'a', 100.0, 5.0, 5.0, Fate::Kept),
        glyph(1, 'b', 105.0, 5.0, 5.0, Fate::Kept),
        glyph(2, 'X', 117.0, 5.0, 5.0, Fate::Removed),
        glyph(3, 'c', 130.0, 5.0, 5.0, Fate::Kept),
        glyph(4, 'd', 135.0, 5.0, 5.0, Fate::Kept),
    ];
    let (targets, _) = laid(glyphs.clone(), Anchor::Start);
    // a b, gap of 20, c d: the jump before X doesn't count, since X goes.
    assert_eq!(
        targets.iter().map(|p| p[0]).collect::<Vec<_>>(),
        vec![100.0, 105.0, 130.0, 135.0]
    );
    let mut kept = glyphs;
    kept[2].fate = Fate::Kept;
    let (targets, gaps) = laid(kept, Anchor::Start);
    assert_eq!(gaps, Vec::<(f64, f64)>::new());
    // a, b, a quarter em (2.5), X, a quarter em, c, then d with no jump.
    assert_eq!(
        targets.iter().map(|p| p[0]).collect::<Vec<_>>(),
        vec![100.0, 105.0, 112.5, 120.0, 125.0]
    );
}

#[test]
fn a_gap_wider_than_two_em_splits_the_line_into_columns() {
    let mut glyphs = line("ab ", "cd", "", 5.0);
    glyphs.push(glyph(glyphs.len(), 'z', 300.0, 5.0, 5.0, Fate::Kept));
    let axes = Axes::of(&glyphs).unwrap_or_else(|| panic!("no axes"));
    let found = segments(&axes, glyphs);
    assert_eq!(found.len(), 2);
    assert!(found[0].lost() && !found[1].lost());
}

#[test]
fn fixed_glyphs_stay_out_of_the_layout() {
    let mut glyphs = line("ab ", "cd", " ef", 5.0);
    glyphs[0].fate = Fate::Fixed;
    let (targets, _) = laid(glyphs, Anchor::Start);
    // "b", " ", " ", "e", "f": "a" keeps its place, outside the layout.
    assert_eq!(targets.len(), 5);
}

#[test]
fn the_anchor_follows_the_edge_the_neighbours_share() {
    assert_eq!(anchor(100.0, 300.0, false, &[(100.0, 400.0)]), Anchor::Start);
    assert_eq!(anchor(100.0, 400.0, false, &[(50.0, 400.0)]), Anchor::End);
    assert_eq!(anchor(100.0, 300.0, false, &[(50.0, 350.0)]), Anchor::Middle);
    // Nothing to judge by: the start in writing order.
    assert_eq!(anchor(100.0, 300.0, false, &[]), Anchor::Start);
    assert_eq!(anchor(100.0, 300.0, true, &[]), Anchor::End);
    assert_eq!(anchor(90.0, 300.0, false, &[(72.0, 400.0)]), Anchor::Start);
    // Right to left: the start in writing order is the right edge.
    assert_eq!(anchor(100.0, 400.0, true, &[(50.0, 400.0)]), Anchor::End);
    assert_eq!(anchor(100.0, 300.0, true, &[(100.0, 400.0)]), Anchor::Start);
    // Justified: both edges shared, the writing start wins.
    assert_eq!(anchor(100.0, 400.0, false, &[(100.0, 400.0)]), Anchor::Start);
    assert_eq!(anchor(100.0, 400.0, true, &[(100.0, 400.0)]), Anchor::End);
}
