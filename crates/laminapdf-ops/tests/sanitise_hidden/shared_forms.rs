//! Low-contrast, tiny and covered text inside Form `XObject`s (#927): it goes only when every
//! place that draws the form hides it, and visible text never changes.

use laminapdf_cos::Object;
use laminapdf_model::OpenOptions;
use laminapdf_ops::{Document, KeptKind, RemovedKind, SanitiseReport};
use laminapdf_test_fixtures::{classic_with_root, stream_body};

use super::{glyphs_on, has, kept, lines, strip};

const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

fn stream(dict: &str, data: &str) -> String {
    String::from_utf8(stream_body(dict, data.as_bytes())).unwrap()
}

/// A form with Helvetica as `/F1` and more dictionary entries `dict`, drawing `content`.
fn form(dict: &str, content: &str) -> String {
    stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [-1000 -1000 1000 1000] \
             /Resources << /Font << /F1 3 0 R >> >> {dict}"
        ),
        content,
    )
}

/// A document of one page for each of `pages` (content, annotations), every page with `/F1` and
/// `/Fm` (object 4, `form`), and `objects` from object 5 on, before the pages' own.
fn drawing(pages: &[(&str, &str)], form: &str, objects: &[&str]) -> Document {
    let first = 5 + objects.len();
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", first + 2 * i)).collect();
    let mut all = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()),
        FONT.to_owned(),
        form.to_owned(),
    ];
    all.extend(objects.iter().map(|o| (*o).to_owned()));
    for (i, (content, annots)) in pages.iter().enumerate() {
        all.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Annots [{annots}] \
             /Resources << /Font << /F1 3 0 R >> /XObject << /Fm 4 0 R >> >> >>",
            first + 2 * i + 1
        ));
        all.push(stream("", content));
    }
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    Document::open(classic_with_root(&all, ""), OpenOptions::default()).unwrap()
}

/// A black line, then a white one.
const WHITE: &str = "BT /F1 12 Tf 72 700 Td (shown) Tj 0 -20 Td 1 1 1 rg (secret) Tj ET";
const DRAW: &str = "q /Fm Do Q";
const DARK: &str = "0 g 50 650 200 100 re f /Fm Do";

/// The decoded content of the form, object 4.
fn content(doc: &Document) -> String {
    let object = doc.object(4).unwrap();
    let Object::Stream(s) = &*object else { panic!() };
    String::from_utf8_lossy(&doc.cos().decode_stream(s).unwrap()).into_owned()
}

fn kept_as_it_was(doc: &mut Document) -> SanitiseReport {
    let before = content(doc);
    let report = strip(doc);
    assert_eq!(content(doc), before, "{report:?}");
    assert!(kept(&report, KeptKind::HiddenTextInForm) > 0, "{report:?}");
    assert!(!has(&report, RemovedKind::HiddenText, "low-contrast"), "{report:?}");
    report
}

#[test]
fn text_every_drawing_hides_goes_from_the_shared_form() {
    let mut doc = drawing(
        &[(DRAW, ""), ("q 1 0 0 1 100 -100 cm /Fm Do Q", "")],
        &form("", WHITE),
        &[],
    );
    let report = strip(&mut doc);
    assert!(!content(&doc).contains("secret"), "{}", content(&doc));
    assert_eq!(lines(&doc), [["shown"], ["shown"]]);
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::HiddenText && r.holder == Some(4)),
        "{report:?}"
    );
    assert_eq!(kept(&report, KeptKind::HiddenTextInForm), 0, "{:?}", report.hidden_kept);
}

#[test]
fn text_one_drawing_shows_stays_and_the_pages_that_hide_it_list_it() {
    let mut doc = drawing(&[(DRAW, ""), (DARK, "")], &form("", WHITE), &[]);
    let report = kept_as_it_was(&mut doc);
    let on: Vec<_> = report
        .hidden_kept
        .iter()
        .filter(|k| k.kind == KeptKind::HiddenTextInForm)
        .map(|k| (k.index, k.count))
        .collect();
    assert_eq!(on, [(Some(0), 6)]);
}

#[test]
fn two_drawings_on_one_page_that_differ_keep_the_text() {
    let page = "/Fm Do 0 g 50 350 200 100 re f q 1 0 0 1 0 -300 cm /Fm Do Q";
    kept_as_it_was(&mut drawing(&[(page, "")], &form("", WHITE), &[]));
}

#[test]
fn only_the_run_every_drawing_hides_goes() {
    let drawn = "BT /F1 12 Tf 72 700 Td 1 1 1 rg (secret) Tj 0 g /F1 0.5 Tf 0 -20 Td (small) Tj ET";
    let mut doc = drawing(&[(DRAW, ""), (DARK, "")], &form("", drawn), &[]);
    let report = strip(&mut doc);
    let now = content(&doc);
    assert!(now.contains("secret") && !now.contains("small"), "{now}");
    assert!(has(&report, RemovedKind::HiddenText, "tiny"), "{report:?}");
    // The white run stays, so nothing says low-contrast text went.
    assert!(!has(&report, RemovedKind::HiddenText, "low-contrast"), "{report:?}");
    assert_eq!(kept(&report, KeptKind::HiddenTextInForm), 6, "{:?}", report.hidden_kept);
}

#[test]
fn a_hidden_word_leaves_a_gap_as_wide_in_every_drawing() {
    let drawn = "BT /F1 12 Tf 72 700 Td (Left ) Tj 1 1 1 rg (secret) Tj 0 g ( Right) Tj ET";
    let mut doc = drawing(&[(DRAW, ""), (DRAW, "")], &form("", drawn), &[]);
    let before = [glyphs_on(&doc, 0), glyphs_on(&doc, 1)];
    strip(&mut doc);
    for (page, before) in before.iter().enumerate() {
        let after = glyphs_on(&doc, page);
        assert_eq!(after.iter().map(|g| g.0.as_str()).collect::<String>(), "Left  Right");
        assert!((after.last().unwrap().1 - before.last().unwrap().1).abs() < 1e-6);
    }
}

/// The form sets no character spacing, so the gap a word leaves depends on the page's.
#[test]
fn drawings_whose_text_state_needs_different_gaps_keep_the_text() {
    let drawn = "BT /F1 12 Tf 72 700 Td (Left ) Tj 1 1 1 rg (secret) Tj 0 g ( Right) Tj ET";
    let mut doc = drawing(&[(DRAW, ""), ("q 3 Tc /Fm Do Q", "")], &form("", drawn), &[]);
    kept_as_it_was(&mut doc);
}

/// A word that goes with its whole text object leaves no gap, whatever the spacing.
#[test]
fn a_whole_text_object_goes_whatever_spacing_it_is_drawn_with() {
    let drawn = "BT /F1 12 Tf 72 700 Td (shown) Tj ET BT /F1 12 Tf 72 600 Td 1 1 1 rg (secret) Tj ET";
    let mut doc = drawing(&[(DRAW, ""), ("q 3 Tc /Fm Do Q", "")], &form("", drawn), &[]);
    strip(&mut doc);
    assert_eq!(lines(&doc), [["shown"], ["shown"]]);
}

#[test]
fn a_drawing_in_invisible_mode_keeps_the_text() {
    let mut doc = drawing(&[(DRAW, ""), ("q 3 Tr /Fm Do Q", "")], &form("", WHITE), &[]);
    kept_as_it_was(&mut doc);
}

#[test]
fn a_drawing_that_clips_with_the_text_keeps_it() {
    let mut doc = drawing(
        &[(DRAW, ""), ("q 7 Tr /Fm Do 0 0 612 792 re f Q", "")],
        &form("", WHITE),
        &[],
    );
    kept_as_it_was(&mut doc);
}

#[test]
fn a_form_an_annotation_also_shows_keeps_its_text() {
    let annot = "<< /Type /Annot /Subtype /Stamp /Rect [300 300 400 400] /AP << /N 4 0 R >> >>";
    let mut doc = drawing(&[(DRAW, ""), ("", "5 0 R")], &form("", WHITE), &[annot]);
    kept_as_it_was(&mut doc);
}

#[test]
fn a_form_a_soft_mask_or_a_pattern_draws_keeps_its_text() {
    let mask = "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 4 0 R >> >>";
    let pattern = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 \
         /Resources << /XObject << /In 4 0 R >> >>",
        "/In Do",
    );
    for (holder, other) in [
        ("ExtGState << /G 5 0 R >>", mask),
        ("Pattern << /P 5 0 R >>", pattern.as_str()),
    ] {
        // A second page's resources name it, so the rewrite keeps it.
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /{holder} >> >>");
        let all = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [6 0 R 8 0 R] /Count 2 >>",
            FONT,
            &form("", WHITE),
            other,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 7 0 R \
             /Resources << /XObject << /Fm 4 0 R >> >> >>",
            &stream("", DRAW),
            &page,
        ];
        let mut doc = Document::open(classic_with_root(&all, ""), OpenOptions::default()).unwrap();
        kept_as_it_was(&mut doc);
    }
}

#[test]
fn text_inside_a_nested_form_goes_when_every_drawing_hides_it() {
    let outer = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /In 4 0 R >> >>",
        "/In Do",
    );
    let mut doc = drawing(&[(DRAW, "")], &form("", WHITE), &[&outer]);
    strip(&mut doc);
    assert!(!content(&doc).contains("secret"), "{}", content(&doc));
}

#[test]
fn covered_text_goes_only_when_every_page_covers_it() {
    let black = "BT /F1 12 Tf 72 700 Td (secret) Tj ET";
    let covered = "/Fm Do 1 0 0 rg 60 690 100 30 re f";
    let mut doc = drawing(&[(covered, ""), (covered, "")], &form("", black), &[]);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"), "{report:?}");
    assert!(!content(&doc).contains("secret"));
    let mut doc = drawing(&[(covered, ""), (DRAW, "")], &form("", black), &[]);
    let before = content(&doc);
    strip(&mut doc);
    assert_eq!(content(&doc), before);
}

#[test]
fn a_covered_word_inside_a_form_keeps_its_gap_and_is_listed() {
    let line = "BT /F1 12 Tf 72 700 Td (Pay secret now) Tj ET";
    let covered = "/Fm Do 0 g 95.5 694 34 16 re f";
    let mut doc = drawing(&[(covered, ""), (covered, "")], &form("", line), &[]);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"), "{report:?}");
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 1, "{report:?}");
}

#[test]
fn a_covered_word_in_an_object_of_its_own_inside_a_form_is_listed() {
    let line = "BT /F1 12 Tf 72 700 Td (Pay ) Tj ET BT /F1 12 Tf 96 700 Td (secret) Tj ET \
                BT /F1 12 Tf 130 700 Td (now) Tj ET";
    let covered = "/Fm Do 0 g 95.5 694 34 16 re f";
    let mut doc = drawing(&[(covered, ""), (covered, "")], &form("", line), &[]);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"), "{report:?}");
    assert_eq!(kept(&report, KeptKind::CoveredTextWidth), 1, "{report:?}");
}

#[test]
fn replacement_text_around_a_drawing_of_an_edited_form_goes() {
    let page = "/Span << /ActualText (secret) >> BDC /Fm Do EMC";
    let mut doc = drawing(&[(page, "")], &form("", WHITE), &[]);
    let report = strip(&mut doc);
    let content = doc.page_content(doc.pages().unwrap().get(0).unwrap().cos()).unwrap();
    assert!(!String::from_utf8_lossy(&content).contains("secret"), "{report:?}");
    assert!(has(&report, RemovedKind::AlternateText, "marked-content"), "{report:?}");
}

/// A viewer draws an appearance and a soft mask's group whatever their dictionaries call them.
#[test]
fn a_form_drawn_by_a_stream_that_isnt_called_a_form_keeps_its_text() {
    let drawer = stream(
        "/BBox [0 0 612 792] /Resources << /XObject << /Fm 4 0 R >> >>",
        "/Fm Do",
    );
    let annot = "<< /Type /Annot /Subtype /Stamp /Rect [0 0 612 792] /AP << /N 5 0 R >> >>";
    kept_as_it_was(&mut drawing(
        &[(DRAW, ""), ("", "6 0 R")],
        &form("", WHITE),
        &[&drawer, annot],
    ));
    let mask = "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 5 0 R >> >>";
    let all = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [7 0 R] /Count 1 >>",
        FONT,
        &form("", WHITE),
        &drawer,
        mask,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 8 0 R \
         /Resources << /XObject << /Fm 4 0 R >> /ExtGState << /G 6 0 R >> >> >>",
        &stream("", DRAW),
    ];
    let mut doc = Document::open(classic_with_root(&all, ""), OpenOptions::default()).unwrap();
    kept_as_it_was(&mut doc);
}

/// A form that sets its own blend mode back to `Normal` is still composited under the page's.
#[test]
fn white_text_in_a_form_composited_under_a_blend_stays() {
    let blended = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Group << /S /Transparency >> \
         /Resources << /Font << /F1 3 0 R >> /ExtGState << /N << /BM /Normal >> >> >>",
        "/N gs BT /F1 12 Tf 72 700 Td 1 1 1 rg (secret) Tj ET",
    );
    let all = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [5 0 R] /Count 1 >>",
        FONT,
        &blended,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R \
         /Resources << /XObject << /Fm 4 0 R >> /ExtGState << /D << /BM /Difference >> >> >> >>",
        &stream("", "/D gs /Fm Do"),
    ];
    let mut doc = Document::open(classic_with_root(&all, ""), OpenOptions::default()).unwrap();
    let before = content(&doc);
    strip(&mut doc);
    assert_eq!(content(&doc), before);
}

/// Planning the pages again after a form is edited merges nothing they list apart.
#[test]
fn what_a_page_keeps_twice_is_still_counted_twice_once_a_form_is_edited() {
    let page = "q -200 0 10 10 re W n Q q -300 0 10 10 re W n Q /Fm Do";
    let mut doc = drawing(&[(page, "")], &form("", WHITE), &[]);
    let report = strip(&mut doc);
    assert!(!content(&doc).contains("secret"), "{report:?}");
    assert_eq!(kept(&report, KeptKind::NotRemovable), 2, "{:?}", report.hidden_kept);
}
