//! Covered text (a failed redaction's box) goes with the fixed 2 em gap an applied redaction
//! leaves, and a box like the cover over it (E12q, E12 plan §3.2, #926); where its line can't
//! be laid out again, it goes with the exact gap and the page lists it.

use super::{KeptKind, RemovedKind, glyphs, has, kept, page, strip};

/// The page's content as written.
fn content(doc: &laminapdf_ops::Document) -> String {
    let pages = doc.pages().unwrap();
    String::from_utf8_lossy(&doc.page_content(pages.get(0).unwrap().cos()).unwrap()).into_owned()
}

/// A line whose middle words a box painted after it covers.
fn covered(line: &str, cover: &str) -> laminapdf_ops::Document {
    page(
        &format!("BT /F1 12 Tf 72 700 Td ({line}) Tj ET {cover}"),
        "",
        "",
        "",
        &[],
    )
}

#[test]
fn covered_words_leave_a_2_em_gap_and_the_rest_of_the_line_moves_up_to_it() {
    let mut doc = covered("Pay John Smith now.", "95 694 62 16 re f");
    let before = glyphs(&doc);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"));
    let after = glyphs(&doc);
    // The space between the two covered words goes with them; the one after stays.
    assert_eq!(after.iter().map(|g| g.0.as_str()).collect::<String>(), "Pay  now.");
    // "John" began at glyph 4; what follows the gap starts 2 em (24 points) on.
    let gap_start = before[4].1;
    assert!((after[4].1 - (gap_start + 24.0)).abs() < 1e-3, "{after:?}");
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 0);
}

#[test]
fn two_names_of_different_widths_strip_to_the_same_content() {
    let mut long = covered("Pay John Smith now.", "95 694 62 16 re f");
    let mut short = covered("Pay Jo Li now.", "95 694 30 16 re f");
    strip(&mut long);
    strip(&mut short);
    assert_eq!(content(&long), content(&short));
}

#[test]
fn the_cover_gives_way_to_a_box_of_its_colour_over_the_gap() {
    let mut doc = covered("Pay John Smith now.", "q 1 0 0 rg 95 694 62 16 re f Q");
    strip(&mut doc);
    let written = content(&doc);
    assert!(!written.contains("95 694 62 16 re"), "{written}");
    assert!(written.contains("1 0 0 rg"), "{written}");
}

#[test]
fn a_cover_over_a_drawing_that_stays_keeps_the_exact_gap_and_is_listed() {
    // A line under the box: taking the box away would show it.
    let mut doc = covered("Pay John Smith now.", "100 702 m 150 702 l S 95 694 62 16 re f");
    let doc_before = glyphs(&doc);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"));
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 1);
    let after = glyphs(&doc);
    let now = |gs: &[(String, f64, f64)]| gs.iter().rev().take(4).map(|g| g.1).collect::<Vec<_>>();
    assert_eq!(now(&after), now(&doc_before));
    assert!(content(&doc).contains("95 694 62 16 re"));
}

#[test]
fn a_cmyk_cover_gives_way_to_a_cmyk_box() {
    let mut doc = covered("Pay John Smith now.", "0 0 0 1 k 95 694 62 16 re f");
    strip(&mut doc);
    let written = content(&doc);
    assert!(written.contains("0 0 0 1 k"), "{written}");
    assert!(!written.contains(" rg"), "{written}");
}

#[test]
fn text_under_an_unapplied_redaction_mark_does_not_move() {
    // The mark over "now." stays, so the line can't move up to the gap.
    let mark = "<< /Type /Annot /Subtype /Redact /Rect [158 696 190 710] >>";
    let mut doc = page(
        "BT /F1 12 Tf 72 700 Td (Pay John Smith now.) Tj ET 95 694 62 16 re f",
        "",
        "",
        "6 0 R",
        &[mark],
    );
    let before = glyphs(&doc);
    let report = strip(&mut doc);
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 1, "{report:?}");
    let now = |gs: &[(String, f64, f64)]| gs.iter().rev().take(4).map(|g| g.1).collect::<Vec<_>>();
    assert_eq!(now(&glyphs(&doc)), now(&before));
}

#[test]
fn tiny_text_after_the_line_that_inherits_spacing_keeps_the_exact_gap() {
    // The second object inherits `2 Tc` from the first, which the relayout would write with 0.
    let mut doc = page(
        "BT /F1 12 Tf 2 Tc 72 700 Td (Pay John Smith now.) Tj ET 95 694 80 16 re f \
         BT /F1 12 Tf 72 600 Td (keep) Tj /F1 0.5 Tf (x) Tj ET",
        "",
        "",
        "",
        &[],
    );
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "tiny"), "{report:?}");
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 1, "{report:?}");
}
