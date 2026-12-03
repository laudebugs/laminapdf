//! `redaction_selection` and `redaction_marks` (E12 plan §3.1) on the text fixtures of
//! `fixtures/redaction/`: every glyph a mark meets goes, whole words with it, and no other; a
//! partly covered glyph, a Type 3 glyph drawn outside its zero `/FontBBox`, and invisible OCR
//! text a little off the scan. The fixtures are written here (`UPDATE_GOLDEN=1` rewrites them).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{classic_with_root, fixture, fixtures_dir, open, stream_body};
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{PageId, UserSpacePoint, UserSpaceRect};
use laminapdf_ops::{
    Document, MarkRedaction, MarkReview, Origin, RedactArea, RedactSelection, ReviewState, SelectionWarning,
    SetReviewState, TermKind, redaction_marks, redaction_selection,
};
use laminapdf_text::TextExtractor;

/// A page of US Letter with `content` drawn in Helvetica (`/F1`, not embedded), any objects
/// after the content stream given by `extra` (numbered from 5), and `resources` added to the
/// page's.
fn page(content: &[u8], resources: &str, extra: &[String]) -> Vec<u8> {
    let content = String::from_utf8(stream_body("", content)).unwrap();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> {resources} >> >>"
        ),
        content,
    ];
    objects.extend(extra.iter().cloned());
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    classic_with_root(&refs, "")
}

/// A name in a kerned `TJ` line, and a second line with another.
fn text_line() -> Vec<u8> {
    page(
        b"BT /F1 12 Tf 72 700 Td [(Case lead: ) -20 (SECRET-text-1) 0 ( Osei)] TJ 0 -20 Td (Contact SECRET-text-2 today) Tj ET",
        "",
        &[],
    )
}

/// Letters 24 points high with spaces between, so each is a word of its own.
fn partial_glyph() -> Vec<u8> {
    page(b"BT /F1 24 Tf 100 600 Td (A B C D) Tj ET", "", &[])
}

/// A Type 3 font with a zero `/FontBBox` whose one glyph, "a", has a zero `d1` box and draws a
/// bar from 0.8 em under the baseline to 2.6 em above it: far outside the default extent its
/// quad gets. Three of them, each a word apart.
fn type3() -> Vec<u8> {
    let procedure = String::from_utf8(stream_body("", b"1000 0 0 0 0 0 d1 0 -800 1000 3400 re f")).unwrap();
    page(
        b"BT /F3 10 Tf 100 500 Td (a) Tj 30 0 Td (a) Tj 30 0 Td (a) Tj ET",
        "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /F3 5 0 R >>",
        &[
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 0 0] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 6 0 R >> /Encoding << /Type /Encoding /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] /Resources << >> >>".to_owned(),
            procedure,
        ],
    )
}

/// A scanned page: a grey image over 100–400 × 380–440, and invisible text (`3 Tr`) drawn
/// 2 points left of where the scan shows it.
fn ocr_misaligned() -> Vec<u8> {
    let image = String::from_utf8(stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode",
        b"80>",
    ))
    .unwrap();
    page(
        b"q 300 0 0 60 100 380 cm /Im0 Do Q BT 3 Tr /F1 12 Tf 108 405 Td (SECRET-ocr-1 filed) Tj ET",
        "/XObject << /Im0 5 0 R >>",
        &[image],
    )
}

/// A fixture: its name, its builder and its secret markers.
/// `text-line.pdf` saved with two marks, as Lamina PDF writes them: a text mark over
/// `SECRET-text-1` and an area over the second line, saved incrementally. What other readers
/// make of a saved mark is checked on it (`pdfjs.json`).
fn saved_mark() -> Vec<u8> {
    use laminapdf_save::{Save, SaveMode, SaveOptions};
    let mut doc = open(&text_line()).with_appearances(AnnotationAppearances);
    let page = first_page(&doc);
    let quads = quads_of(&doc, "SECRET-text-1");
    doc.apply_all(
        Origin::Local,
        [
            MarkRedaction::new(page.clone(), RedactArea::text(quads)).into(),
            MarkRedaction::new(page, area(60.0, 670.0, 300.0, 690.0)).into(),
        ],
    )
    .unwrap();
    let mut bytes = Vec::new();
    doc.save(&mut bytes, &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap();
    bytes
}

type Fixture = (&'static str, fn() -> Vec<u8>, &'static str);

const FIXTURES: [Fixture; 5] = [
    ("text-line", text_line, "SECRET-text-1 SECRET-text-2"),
    ("partial-glyph", partial_glyph, ""),
    ("text-type3", type3, ""),
    ("text-ocr-misaligned", ocr_misaligned, "SECRET-ocr-1"),
    ("saved-mark", saved_mark, "SECRET-text-1 SECRET-text-2"),
];

/// pdf.js reads a saved mark as a `Redact` annotation, beside Lamina PDF (facts in
/// `fixtures/redaction/pdfjs.json`, from `tools/fixtures/pdfjs_annotations.mjs`).
#[test]
fn pdfjs_reads_a_saved_mark_as_a_redact_annotation() {
    let facts: serde_json::Value = serde_json::from_slice(&fixture("redaction/pdfjs.json")).unwrap();
    let theirs: Vec<&str> = facts["files"]["saved-mark.pdf"][0]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["subtype"].as_str().unwrap())
        .collect();
    let doc = open(&fixture("redaction/saved-mark.pdf"));
    let ours = redaction_marks(&doc).unwrap().len();
    assert_eq!((theirs, ours), (vec!["Redact", "Redact"], 2));
}

fn updating() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some()
}

/// Each fixture's committed bytes are what its builder writes, and its `.expected.json` lists
/// its secret markers on page text.
#[test]
fn the_fixtures_match_their_builders() {
    for (name, build, markers) in FIXTURES {
        let bytes = build();
        let markers: Vec<serde_json::Value> = markers
            .split_whitespace()
            .map(|m| serde_json::json!({ "text": m, "page": 0, "layer": "page-text" }))
            .collect();
        let expected = format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::json!({ "markers": markers })).unwrap()
        );
        if updating() {
            let dir = fixtures_dir().join("redaction");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{name}.pdf")), &bytes).unwrap();
            std::fs::write(dir.join(format!("{name}.expected.json")), &expected).unwrap();
            continue;
        }
        assert!(
            bytes == fixture(&format!("redaction/{name}.pdf")),
            "{name}: run with UPDATE_GOLDEN=1"
        );
        assert_eq!(
            String::from_utf8(fixture(&format!("redaction/{name}.expected.json"))).unwrap(),
            expected,
            "{name}"
        );
    }
}

fn doc(name: &str) -> Document {
    open(&fixture(&format!("redaction/{name}.pdf"))).with_appearances(AnnotationAppearances)
}

fn first_page(doc: &Document) -> PageId {
    doc.pages().unwrap().get(0).unwrap().id().clone()
}

fn select(doc: &Document, areas: &[RedactArea]) -> RedactSelection {
    redaction_selection(doc, &first_page(doc), areas).unwrap()
}

/// The text of the glyphs a selection takes, in content order.
fn taken(doc: &Document, selection: &RedactSelection) -> String {
    let pages = doc.pages().unwrap();
    let text = TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap();
    selection
        .glyphs
        .iter()
        .map(|g| text.glyphs[g.index].text.as_str())
        .collect()
}

/// The quads of the glyphs that spell `word` on the page, one per glyph, in user space and
/// `/QuadPoints` order: what a text selection gives a mark.
fn quads_of(doc: &Document, word: &str) -> Vec<[UserSpacePoint; 4]> {
    let pages = doc.pages().unwrap();
    let text = TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap();
    let all: String = text.glyphs.iter().map(|g| g.text.as_str()).collect();
    let start = all.find(word).unwrap();
    // One character per glyph in these fixtures.
    text.glyphs[start..start + word.chars().count()]
        .iter()
        .map(|g| {
            let [a, b, c, d] = g.quad.map(|p| text.frame.to_user_space(p));
            [d, c, a, b]
        })
        .collect()
}

fn area(x0: f64, y0: f64, x1: f64, y1: f64) -> RedactArea {
    RedactArea::area(UserSpaceRect::from_corners(x0, y0, x1, y1))
}

mod text {
    use super::*;

    #[test]
    fn a_text_mark_takes_exactly_its_glyphs() {
        let doc = doc("text-line");
        let selection = select(&doc, &[RedactArea::text(quads_of(&doc, "SECRET-text-1"))]);
        assert_eq!(taken(&doc, &selection), "SECRET-text-1");
        assert_eq!(
            selection.stretches.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["SECRET-text-1"]
        );
    }

    #[test]
    fn part_of_a_word_takes_the_word_and_not_its_neighbours() {
        let doc = doc("text-line");
        // The "sei" of "Osei", on the first line only.
        let quads = quads_of(&doc, "sei");
        let selection = select(&doc, &[RedactArea::text(quads)]);
        assert_eq!(taken(&doc, &selection), "Osei");
    }

    #[test]
    fn an_area_over_text_keeps_its_box_only_where_there_is_no_text() {
        let doc = doc("text-line");
        // Round both lines' names and a margin under them.
        let selection = select(&doc, &[area(60.0, 600.0, 400.0, 715.0)]);
        assert_eq!(
            taken(&doc, &selection),
            "Case lead: SECRET-text-1 OseiContact SECRET-text-2 today"
        );
        assert_eq!(selection.stretches.len(), 2);
        // What is left of the area covers no glyph, and every stretch has its 2 em box.
        assert_ne!(selection.areas.len(), 0);
        assert!(selection.stretches.iter().all(|s| s.snapped.is_some()));
    }

    /// UAX #29's words, as the shipped selection takes them; the gated build takes whole
    /// tokens (#973), in the test after this one.
    #[cfg(not(laminapdf_unstable_redaction))]
    #[test]
    fn the_terms_are_the_stretch_ticked_and_its_long_words_unticked() {
        let doc = doc("text-line");
        let selection = select(&doc, &[RedactArea::text(quads_of(&doc, "Contact SECRET"))]);
        let terms: Vec<(&str, TermKind, bool)> = selection
            .terms
            .iter()
            .map(|t| (t.text.as_str(), t.kind, t.ticked))
            .collect();
        assert_eq!(
            terms,
            [
                ("Contact SECRET", TermKind::Stretch, true),
                ("Contact", TermKind::Word, false),
                ("SECRET", TermKind::Word, false),
            ]
        );
    }

    #[test]
    fn a_text_mark_over_no_text_keeps_its_quads() {
        let doc = doc("text-line");
        let p = UserSpacePoint::new;
        let quad = [p(300.0, 300.0), p(400.0, 300.0), p(300.0, 290.0), p(400.0, 290.0)];
        let selection = select(&doc, &[RedactArea::text(vec![quad])]);
        assert_eq!((selection.glyphs.len(), selection.areas.len()), (0, 1));
    }
}

mod partial_glyph {
    use super::*;

    /// The box of "C" (third letter) along x: the page's own text gives it.
    fn c_box(doc: &Document) -> (f64, f64) {
        let q = quads_of(doc, "C")[0];
        (q[0].x, q[1].x)
    }

    #[test]
    fn a_sliver_of_a_glyph_takes_it() {
        let doc = doc("partial-glyph");
        let (_, right) = c_box(&doc);
        let selection = select(&doc, &[area(right - 0.2, 590.0, right, 610.0)]);
        assert_eq!(taken(&doc, &selection), "C");
    }

    #[test]
    fn an_area_that_only_touches_a_glyphs_edge_takes_nothing() {
        let doc = doc("partial-glyph");
        let (left, _) = c_box(&doc);
        let selection = select(&doc, &[area(left - 3.0, 590.0, left, 610.0)]);
        assert_eq!(taken(&doc, &selection), " ");
    }
}

mod type3 {
    use super::*;

    #[test]
    fn a_glyph_drawn_outside_its_zero_font_box_is_taken_by_its_ink() {
        let doc = doc("text-type3");
        // Above the middle glyph's quad (500–508 with the default extent), over its bar only.
        let selection = select(&doc, &[area(132.0, 515.0, 138.0, 520.0)]);
        let shows: Vec<u32> = selection.glyphs.iter().map(|g| g.show).collect();
        assert_eq!(shows, [1]);
    }

    #[test]
    fn an_area_beside_the_bars_takes_none() {
        let doc = doc("text-type3");
        let selection = select(&doc, &[area(115.0, 515.0, 125.0, 520.0)]);
        assert_eq!(selection.glyphs.len(), 0);
    }
}

mod ocr {
    use super::*;

    #[cfg(not(laminapdf_unstable_redaction))]
    #[test]
    fn invisible_text_within_a_point_of_the_mark_goes_with_its_word() {
        let doc = doc("text-ocr-misaligned");
        // A mark drawn on the scan's ink ends 0.6 points short of the invisible "S".
        let s = quads_of(&doc, "S")[0];
        let selection = select(&doc, &[area(s[0].x - 5.0, 400.0, s[0].x - 0.6, 420.0)]);
        assert_eq!(taken(&doc, &selection), "SECRET");
        assert!(selection.stretches.iter().all(|s| s.invisible && s.snapped.is_none()));
    }

    #[test]
    fn invisible_text_more_than_a_point_away_stays_and_the_page_warns() {
        let doc = doc("text-ocr-misaligned");
        let s = quads_of(&doc, "S")[0];
        let selection = select(&doc, &[area(s[0].x - 10.0, 400.0, s[0].x - 1.5, 420.0)]);
        assert_eq!(
            (taken(&doc, &selection), selection.warnings),
            (String::new(), vec![SelectionWarning::OcrMayNotLineUp])
        );
    }
}

mod marks {
    use super::*;

    #[test]
    fn the_review_list_gives_each_marks_state_and_the_text_under_it() {
        let mut doc = doc("text-line");
        let page = first_page(&doc);
        let quads = quads_of(&doc, "SECRET-text-1");
        let applied = doc
            .apply_all(
                Origin::Local,
                [
                    MarkRedaction::new(page.clone(), RedactArea::text(quads)).into(),
                    MarkRedaction::new(page, area(60.0, 670.0, 100.0, 690.0)).into(),
                ],
            )
            .unwrap();
        let ids = applied.created_annotations;
        doc.apply_all(
            Origin::Local,
            [SetReviewState::new(ids[0].clone(), ReviewState::Accepted).into()],
        )
        .unwrap();
        let marks = redaction_marks(&doc).unwrap();
        let summary: Vec<(MarkReview, &str)> = marks.iter().map(|m| (m.review, m.text.as_str())).collect();
        assert_eq!(
            summary,
            [
                (MarkReview::Accepted, "SECRET-text-1"),
                (MarkReview::ToReview, "Contact")
            ]
        );
    }

    /// A mark in Acrobat's shape (an area by `/Rect`, an `/RO` overlay form, no review state)
    /// reads as to review, with its overlay form noted, which applying ignores.
    #[test]
    fn a_mark_another_tool_made_is_to_review_and_its_overlay_form_is_noted() {
        let overlay = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10]",
            b"0 g 0 0 10 10 re f",
        ))
        .unwrap();
        let content = String::from_utf8(stream_body(
            "",
            b"BT /F1 12 Tf 72 700 Td (Case lead: SECRET-text-1) Tj ET",
        ))
        .unwrap();
        let bytes = classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [5 0 R] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
                &content,
                "<< /Type /Annot /Subtype /Redact /Rect [130 695 240 712] /IC [0 0 0] /OverlayText (Withheld) /RO 6 0 R /T (Acrobat user) >>",
                &overlay,
            ],
            "",
        );
        let doc = open(&bytes);
        let marks = redaction_marks(&doc).unwrap();
        assert_eq!(
            marks
                .iter()
                .map(|m| (m.review, m.has_overlay_form, m.mark.look.overlay_text.as_deref()))
                .collect::<Vec<_>>(),
            [(MarkReview::ToReview, true, Some("Withheld"))]
        );
        assert!(marks[0].text.contains("SECRET-text-1"), "{}", marks[0].text);
    }
}

mod fail_closed {
    use super::*;

    /// Text shown in a font the page's resources don't have: the extractor places no glyph for
    /// it, so a selection can't judge it and says so.
    #[test]
    fn text_in_a_missing_font_makes_the_selection_warn_that_it_is_incomplete() {
        let bytes = page(
            b"BT /F1 12 Tf 72 700 Td (Readable) Tj /F9 12 Tf 0 -20 Td (SECRET-text-9) Tj ET",
            "",
            &[],
        );
        let doc = open(&bytes);
        let selection = select(&doc, &[area(0.0, 0.0, 612.0, 792.0)]);
        assert_eq!(
            (taken(&doc, &selection), selection.warnings),
            ("Readable".to_owned(), vec![SelectionWarning::UnreadableText])
        );
    }

    #[test]
    fn a_readable_page_has_no_such_warning() {
        let doc = doc("text-line");
        let selection = select(&doc, &[area(0.0, 0.0, 612.0, 792.0)]);
        assert_eq!(selection.warnings, Vec::new());
    }

    /// An area as large as a float allows still takes everything: its corners are held near the
    /// page, not left to overflow.
    #[test]
    fn an_area_of_the_largest_finite_size_takes_every_glyph() {
        let doc = doc("text-line");
        let huge = area(-1e308, -1e308, 1e308, 1e308);
        let all = select(&doc, &[area(0.0, 0.0, 612.0, 792.0)]);
        let selection = select(&doc, &[huge]);
        assert_eq!(selection.glyphs.len(), all.glyphs.len());
        assert_ne!(all.glyphs.len(), 0);
    }

    /// A page of `content` in the font `font` (`/F1`), on its own.
    fn font_page(font: &str, content: &[u8]) -> Document {
        let stream = String::from_utf8(stream_body("", content)).unwrap();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 {font} >> >> >>"
        );
        open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                &page,
                &stream,
            ],
            "",
        ))
    }

    fn warns(doc: &Document) -> bool {
        select(doc, &[area(0.0, 0.0, 612.0, 792.0)])
            .warnings
            .contains(&SelectionWarning::UnreadableText)
    }

    const DESCRIPTOR: &str = "/FontDescriptor << /Type /FontDescriptor /FontName /ABCDEF+Foo /Flags 32 /Ascent 900 /Descent -200 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /StemV 80 >>";

    /// A TrueType font that isn't one of the standard 14 and has no `/Widths`: every glyph has
    /// no width here, while a viewer draws it with the program's. A space in the show, or
    /// character spacing, must not hide that.
    #[test]
    fn a_font_without_widths_is_unreadable_whatever_else_the_show_holds() {
        let font = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Foo /FirstChar 32 /LastChar 126 {DESCRIPTOR} >>"
        );
        assert!(warns(&font_page(&font, b"BT /F1 12 Tf 72 700 Td (SECRET Osei) Tj ET")));
        assert!(warns(&font_page(
            &font,
            b"BT /F1 12 Tf 0.2 Tc 72 700 Td (SECRETOsei) Tj ET"
        )));
    }

    /// A Type 0 font whose predefined CMap isn't bundled, or that has no CIDFont: its codes and
    /// widths are guesses.
    #[test]
    fn a_type0_font_read_by_guess_is_unreadable() {
        let unknown = "<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /90ms-RKSJ-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /X /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /DW 1000 >>] >>";
        let orphan = "<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H >>";
        for font in [unknown, orphan] {
            assert!(
                warns(&font_page(font, b"BT /F1 12 Tf 72 700 Td <0041004200430044> Tj ET")),
                "{font}"
            );
        }
    }

    /// What has no width on purpose is placed as written: a combining mark in a show of its own
    /// (an Arabic vowel mark), a zero-width space, text at size 0 or squeezed to nothing by `Tz`.
    #[test]
    fn marks_format_characters_and_text_of_no_size_are_not_unreadable() {
        let marks = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Foo /FirstChar 65 /LastChar 67 /Widths [600 0 0] /Encoding << /Differences [65 /A /uni064F /uni200B] >> {DESCRIPTOR} >>"
        );
        let helvetica = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
        for (font, content) in [
            (marks.as_str(), &b"BT /F1 12 Tf 72 700 Td (A) Tj (B) Tj (C) Tj ET"[..]),
            (helvetica, b"BT /F1 0 Tf 72 700 Td (hidden) Tj ET"),
            (helvetica, b"BT /F1 12 Tf 0 Tz 72 700 Td (hidden) Tj ET"),
        ] {
            let doc = font_page(font, content);
            assert!(!warns(&doc), "{}", String::from_utf8_lossy(content));
        }
    }

    /// Of every fixture in the repository, the only pages whose text a selection can't place
    /// are those that are built for it.
    #[test]
    fn only_fixtures_made_unreadable_warn_that_their_text_is_unreadable() {
        let mut found = Vec::new();
        let mut stack = vec![fixtures_dir()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "pdf") {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&path) else { continue };
                let Ok(doc) = Document::open(bytes, laminapdf_cos::OpenOptions::default()) else {
                    continue;
                };
                let Ok(pages) = doc.pages() else { continue };
                let ids: Vec<PageId> = pages.iter().take(50).map(|p| p.id().clone()).collect();
                drop(pages);
                let whole = [area(-1e5, -1e5, 1e5, 1e5)];
                for (index, id) in ids.iter().enumerate() {
                    if let Ok(selection) = redaction_selection(&doc, id, &whole)
                        && selection.warnings.contains(&SelectionWarning::UnreadableText)
                    {
                        // `/` on every platform, so the name compares the same on Windows.
                        let name = path
                            .strip_prefix(fixtures_dir())
                            .unwrap_or(&path)
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/");
                        found.push(format!("{name} p{index}"));
                    }
                }
            }
        }
        found.sort();
        found.dedup_by(|a, b| a.split(' ').next() == b.split(' ').next());
        let files: Vec<&str> = found.iter().filter_map(|f| f.split(' ').next()).collect();
        assert_eq!(files, ["errors/marker-text.pdf"], "{found:?}");
    }

    /// Another tool's text mark tight round the letters of a font whose stated ascent (2600) is
    /// far above them still takes them. (That a selection's line box takes nothing from the
    /// next line, with ordinary leading, is `select`'s unit test.)
    #[test]
    fn a_tight_mark_over_a_font_with_a_towering_ascent_takes_its_letters() {
        let widths = vec!["600"; 26].join(" ");
        let font = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /Tall /FirstChar 65 /LastChar 90 /Widths [{widths}] /FontDescriptor << /Type /FontDescriptor /FontName /Tall /Flags 32 /Ascent 2600 /Descent -400 /FontBBox [0 -400 1000 2600] /ItalicAngle 0 /StemV 80 >> >>"
        );
        let doc = font_page(&font, b"BT /F1 12 Tf 72 700 Td (SECRET) Tj ET");
        let p = UserSpacePoint::new;
        let quad = [p(72.0, 710.0), p(250.0, 710.0), p(72.0, 697.0), p(250.0, 697.0)];
        let selection = select(&doc, &[RedactArea::text(vec![quad])]);
        assert_eq!(selection.glyphs.len(), 6);
    }

    /// The indices of the glyphs `areas` take on `doc`'s page.
    fn taken_indices(doc: &Document, areas: &[RedactArea]) -> Vec<usize> {
        select(doc, areas).glyphs.iter().map(|g| g.index).collect()
    }

    fn text_quad(x0: f64, y0: f64, x1: f64, y1: f64) -> RedactArea {
        let p = UserSpacePoint::new;
        RedactArea::text(vec![[p(x0, y1), p(x1, y1), p(x0, y0), p(x1, y0)]])
    }

    /// Vertical writing: two columns at x 300 and 286 (Identity-V, 12 points). A text mark over
    /// the first column's glyphs takes them, and never the glyph below the last one marked or
    /// any of the second column.
    #[test]
    fn a_text_mark_in_vertical_writing_keeps_to_its_glyphs_and_its_column() {
        let to_unicode = String::from_utf8(stream_body("", b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def 1 begincodespacerange <0000> <FFFF> endcodespacerange 6 beginbfchar <0001> <0041> <0002> <0020> <0003> <0042> <0004> <0044> <0005> <0020> <0006> <0045> endbfchar endcmap CMapName currentdict /CMap defineresource pop end end")).unwrap();
        let font = "<< /Type /Font /Subtype /Type0 /BaseFont /V /Encoding /Identity-V /ToUnicode 5 0 R /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /V /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /FontDescriptor << /Type /FontDescriptor /FontName /V /Flags 4 /Ascent 880 /Descent -120 /FontBBox [0 -120 1000 880] /ItalicAngle 0 /StemV 80 >> >>] >>";
        let stream = String::from_utf8(stream_body(
            "",
            b"BT /F1 12 Tf 300 700 Td <000100020003> Tj ET BT /F1 12 Tf 286 700 Td <000400050006> Tj ET",
        ))
        .unwrap();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 {font} >> >> >>"
        );
        let doc = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                &page,
                &stream,
                &to_unicode,
            ],
            "",
        ));
        // Glyphs 0 to 2 are the first column (A, space, B), 3 to 5 the second (D, space, E).
        assert_eq!(taken_indices(&doc, &[text_quad(294.0, 688.5, 306.0, 699.5)]), [0]);
        assert_eq!(taken_indices(&doc, &[text_quad(294.0, 676.5, 306.0, 699.5)]), [0, 1]);
        assert_eq!(taken_indices(&doc, &[text_quad(294.0, 664.5, 306.0, 699.5)]), [0, 1, 2]);
    }

    /// A width that isn't a number keeps its slot, as viewers keep it, so the glyphs after it
    /// are where a viewer draws them; the page warns that its widths are a guess.
    #[test]
    fn a_width_that_isnt_a_number_keeps_its_slot_and_the_page_warns() {
        let font = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /Foo /FirstChar 65 /LastChar 69 /Widths [500 null 2000 500 500] {DESCRIPTOR} >>"
        );
        let doc = font_page(&font, b"BT /F1 10 Tf 100 700 Td (ACD) Tj ET");
        // A viewer draws D at 100 + 5 + 20 = 125 to 130: an area there takes it, with its word.
        let selection = select(&doc, &[area(125.5, 695.0, 129.5, 708.0)]);
        assert_eq!(
            (taken(&doc, &selection), selection.warnings),
            ("ACD".to_owned(), vec![SelectionWarning::UnreadableText])
        );
    }

    /// The same for a CID font's `/W`: a value that isn't a number in a run keeps its slot and
    /// warns, and a code given by reference is read.
    #[test]
    fn a_cid_width_run_keeps_its_slots_and_reads_a_code_by_reference() {
        let cid = |w: &str| {
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /C /Encoding /Identity-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /C /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W {w} /FontDescriptor << /Type /FontDescriptor /FontName /C /Flags 4 /Ascent 800 /Descent -200 /FontBBox [0 -200 1000 800] /ItalicAngle 0 /StemV 80 >> >>] >>"
            )
        };
        let gap = font_page(
            &cid("[1 [500 null 2000 500]]"),
            b"BT /F1 10 Tf 100 700 Td <000100030004> Tj ET",
        );
        assert!(warns(&gap));
        // CID 4 starts after CID 1 (5 points) and CID 3 (20 points): at 125.
        let starts = |doc: &Document| -> Vec<f64> {
            let pages = doc.pages().unwrap();
            let text = TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap();
            text.glyphs.iter().map(|g| (g.origin.x * 10.0).round() / 10.0).collect()
        };
        assert_eq!(starts(&gap), [100.0, 105.0, 125.0]);
        let stream = String::from_utf8(stream_body("", b"BT /F1 10 Tf 100 700 Td <000100030004> Tj ET")).unwrap();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 {} >> >> >>",
            cid("[5 0 R [2000] 3 [500]]")
        );
        let by_reference = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                &page,
                &stream,
                "1",
            ],
            "",
        ));
        // CID 1 is 2000 wide through the code given by reference: CID 3 starts at 120.
        assert_eq!(starts(&by_reference), [100.0, 120.0, 125.0]);
    }
}

/// The selection behind the redaction gate takes the whole whitespace-delimited token a mark
/// takes part of (#973, pending the owner's decision): the preview and applying both use it.
#[cfg(laminapdf_unstable_redaction)]
mod whole_tokens {
    use super::*;

    #[test]
    fn the_terms_are_the_whole_token_ticked_and_its_long_words_unticked() {
        let doc = doc("text-line");
        let selection = select(&doc, &[RedactArea::text(quads_of(&doc, "Contact SECRET"))]);
        let terms: Vec<(&str, TermKind, bool)> = selection
            .terms
            .iter()
            .map(|t| (t.text.as_str(), t.kind, t.ticked))
            .collect();
        assert_eq!(
            terms,
            [
                ("Contact SECRET-text-2", TermKind::Stretch, true),
                ("Contact", TermKind::Word, false),
                ("SECRET", TermKind::Word, false),
                ("text", TermKind::Word, false),
            ]
        );
    }

    #[test]
    fn invisible_text_within_a_point_of_the_mark_goes_with_its_token() {
        let doc = doc("text-ocr-misaligned");
        let s = quads_of(&doc, "S")[0];
        let selection = select(&doc, &[area(s[0].x - 5.0, 400.0, s[0].x - 0.6, 420.0)]);
        assert_eq!(taken(&doc, &selection), "SECRET-ocr-1");
    }
}
