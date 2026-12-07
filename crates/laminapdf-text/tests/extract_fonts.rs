//! Text extraction (todos B9b, B9d): the text goldens extract the text their samples drew (as
//! pypdf, pdf.js and pdftotext read it, `fixtures/text/extracted.json` and
//! `fixtures/build/facts.json`, but for each extractor's listed mistakes),
//! glyph origins follow `/Widths`, `TJ`, `Tc`, `Tw` and `Tz` (§9.4.4), and broken fonts degrade
//! with warnings.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure (serde_json `Value` indexing returns `Null` when absent)"
)]

use laminapdf_cos::OpenOptions;
use laminapdf_model::Document;
use laminapdf_syntax::Dict;
use laminapdf_text::{PageText, TextExtractor};
use serde_json::Value;

mod common;

use common::extract::{extract, font, helvetica, page};

use laminapdf_test_fixtures::fixture;

fn pages_text(bytes: Vec<u8>) -> (Vec<PageText>, Document) {
    let doc = Document::open(bytes, OpenOptions::default()).expect("opens");
    let mut extractor = TextExtractor::new();
    let pages = doc.pages().expect("pages");
    let text = pages
        .iter()
        .map(|page| extractor.page(&doc, &page).expect("extracts"))
        .collect();
    drop(pages);
    (text, doc)
}

fn compare(name: &str, expected: &[Vec<String>]) {
    let (pages, doc) = pages_text(fixture(&format!("golden/{name}")));
    assert_eq!(pages.len(), expected.len(), "{name}: pages");
    for (i, (page, want)) in pages.iter().zip(expected).enumerate() {
        assert_eq!(&page.lines(), want, "{name} page {i}");
        assert_eq!(page.unmapped, 0, "{name} page {i}");
    }
    assert_eq!(doc.warnings(), [], "{name}");
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("lines")
        .iter()
        .map(|s| s.as_str().expect("a line").to_owned())
        .collect()
}

/// The extractors whose output is the reference, in order of preference.
const EXTRACTORS: [&str; 3] = ["pypdf", "pdfjs", "pdftotext"];

/// The drawn text of each line: the first extractor's line that its exceptions file does not
/// list as one that extractor gets wrong (every line has one: the exceptions tests check that
/// each listed line differs from the drawn text and that the others equal it).
fn drawn(lines: impl Fn(&str) -> Vec<Vec<String>>, excepted: impl Fn(&str, usize, usize) -> bool) -> Vec<Vec<String>> {
    let reference = lines(EXTRACTORS[0]);
    reference
        .iter()
        .enumerate()
        .map(|(page, page_lines)| {
            (0..page_lines.len())
                .map(|line| {
                    EXTRACTORS
                        .iter()
                        .find(|e| !excepted(e, page, line))
                        .and_then(|e| lines(e).get(page)?.get(line).cloned())
                        .expect("an extractor that gets the line right")
                })
                .collect()
        })
        .collect()
}

fn exceptions(rel: &str) -> Vec<Value> {
    let file: Value = serde_json::from_slice(&fixture(rel)).expect("json");
    file["exceptions"].as_array().expect("exceptions").clone()
}

/// Every line, right to left included (logical order: `ActualText`, or bidi over the glyphs'
/// positions, todo B9d), equals the text the sample drew.
#[test]
fn text_goldens_extract_the_drawn_text() {
    for (name, _, lines) in common::samples::GOLDENS {
        let drawn: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        compare(name, &[drawn]);
    }
}

/// The builder's goldens: the drawn text is each line as the extractors read it, but for the
/// lines its exceptions file lists for that extractor.
#[test]
fn builder_goldens_extract_the_drawn_text() {
    let facts: Value = serde_json::from_slice(&fixture("build/facts.json")).expect("json");
    let listed = exceptions("build/extraction-exceptions.json");
    for name in [
        "build-text-latin.pdf",
        "build-text-multiscript.pdf",
        "links-and-outlines.pdf",
    ] {
        let expected = drawn(
            |e| {
                facts["files"][name][e]["pages"]
                    .as_array()
                    .expect("pages")
                    .iter()
                    .map(strings)
                    .collect()
            },
            |e, page, line| {
                listed
                    .iter()
                    .any(|x| x["file"] == name && x["extractor"] == e && x["page"] == page && x["line"] == line)
            },
        );
        compare(name, &expected);
    }
}

fn xs(text: &PageText) -> Vec<f64> {
    text.glyphs
        .iter()
        .map(|g| (g.origin.x * 1000.0).round() / 1000.0)
        .collect()
}

#[test]
fn tj_adjustments_move_the_glyphs_as_research_03_computes() {
    // Research 03 §2.6: W = 944, A = V = E = 667 at 24 pt from x = 72; E ends at 139.8, and
    // the −300 adjustment adds 7.2 (a space: over a quarter of the size).
    let doc = page(
        b"BT /F1 24 Tf 72 700 Td [(W) 120 (AVE) -300 (k)] TJ ET",
        vec![helvetica()],
        OpenOptions::default(),
    );
    let text = extract(&doc).expect("extracts");
    assert_eq!(
        (xs(&text), text.lines()),
        (vec![72.0, 91.776, 107.784, 123.792, 147.0], vec!["WAVE k".to_owned()])
    );
}

#[test]
fn widths_move_the_text_matrix_across_shows() {
    let doc = page(
        b"BT /F1 10 Tf 0 0 Td (AB) Tj (C) Tj ET",
        vec![helvetica()],
        OpenOptions::default(),
    );
    // A = B = 667 at 10 pt.
    assert_eq!(xs(&extract(&doc).expect("extracts")), [0.0, 6.67, 13.34]);
}

#[test]
fn char_and_word_spacing_and_horizontal_scaling_apply() {
    // Space = 278, A = 667; Tc 1, Tw 2 (code 32 only), Tz 50.
    let doc = page(
        b"BT /F1 10 Tf 1 Tc 2 Tw 50 Tz ( A) Tj ET",
        vec![helvetica()],
        OpenOptions::default(),
    );
    assert_eq!(xs(&extract(&doc).expect("extracts")), [0.0, 2.89]);
}

#[test]
fn the_ctm_and_text_matrix_scale_positions_and_sizes() {
    let doc = page(
        b"2 0 0 2 10 20 cm BT /F1 10 Tf 1 0 0 1 5 5 Tm (A) Tj ET",
        vec![helvetica()],
        OpenOptions::default(),
    );
    let glyph = extract(&doc).expect("extracts").glyphs.remove(0);
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    assert_eq!(
        (
            (glyph.origin.x, glyph.origin.y),
            (round(glyph.advance.0), glyph.advance.1),
            glyph.size
        ),
        ((20.0, 30.0), (13.34, 0.0), 20.0)
    );
}

#[test]
fn a_baseline_change_starts_a_new_line() {
    let doc = page(
        b"BT /F1 10 Tf 0 100 Td (Hello) Tj 0 -12 Td (world) Tj 1 Ts /F2 10 Tf (!) Tj ET",
        vec![
            helvetica(),
            font("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>"),
        ],
        OpenOptions::default(),
    );
    // The raised "!" is a run of its own (another font), so `lines()` decides it stays.
    let text = extract(&doc).expect("extracts");
    assert_eq!(
        (text.runs.len(), text.lines()),
        (3, vec!["Hello".to_owned(), "world!".to_owned()])
    );
}

fn unmapped_font() -> Dict {
    font("<< /Type /Font /Subtype /Type1 /BaseFont /X /Encoding << /Differences [1 /g37 /A] >> >>")
}

#[test]
fn unmapped_glyphs_extract_as_replacement_characters_with_a_warning() {
    let doc = page(
        b"BT /F1 10 Tf <0102> Tj ET",
        vec![unmapped_font()],
        OpenOptions::default(),
    );
    let text = extract(&doc).expect("extracts");
    let codes: Vec<&str> = doc.warnings().iter().map(laminapdf_cos::Warning::code).collect();
    assert_eq!(
        (text.lines(), text.unmapped, codes),
        (vec!["\u{FFFD}A".to_owned()], 1, vec!["unmapped-glyph"])
    );
}

#[test]
fn strict_mode_fails_on_an_unmapped_glyph() {
    let doc = page(
        b"BT /F1 10 Tf <01> Tj ET",
        vec![unmapped_font()],
        OpenOptions::default().with_strict(true),
    );
    let error = extract(&doc).expect_err("strict");
    assert_eq!(error.code(), "strict");
}

#[test]
fn a_broken_font_warns_once_and_still_extracts() {
    let broken = font("<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H >>");
    let doc = page(
        b"BT /F1 10 Tf <0041> Tj <0042> Tj ET",
        vec![broken],
        OpenOptions::default(),
    );
    let text = extract(&doc).expect("extracts");
    let codes: Vec<&str> = doc.warnings().iter().map(laminapdf_cos::Warning::code).collect();
    assert_eq!((text.glyphs.len(), codes), (2, vec!["font-invalid", "unmapped-glyph"]));
}

#[test]
fn text_without_a_font_is_skipped() {
    let doc = page(b"BT (A) Tj ET", vec![], OpenOptions::default());
    assert_eq!(extract(&doc).expect("extracts").glyphs, []);
}

/// A page that shows byte 0xE9 in Helvetica, whose encoding dictionary's `/BaseEncoding` is an
/// indirect `/WinAnsiEncoding` (0xE9 is é there, Ø in `/StandardEncoding`), and whose
/// `/ToUnicode` is the name `/Identity-H`.
fn indirect_base_encoding() -> Vec<u8> {
    let content = laminapdf_test_fixtures::stream_body("", b"BT /F1 12 Tf 10 10 Td <E9> Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        String::from_utf8(content).expect("ASCII"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /BaseEncoding 6 0 R >> \
         /ToUnicode /Identity-H >>"
            .to_owned(),
        "/WinAnsiEncoding".to_owned(),
    ];
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    laminapdf_test_fixtures::classic_with_root(&refs, "")
}

/// A page that shows "Potato" in 24 pt Helvetica without `/Widths`, whose `/BaseFont` is written
/// as `base_font`: the name itself, or a reference to the name object 6, which holds `named` (ISO
/// 32000-2 §7.3.10 lets any value be indirect).
fn base_font_page(base_font: &str, named: &str) -> Vec<u8> {
    let content = laminapdf_test_fixtures::stream_body("", b"BT /F1 24 Tf 10 10 Td (Potato) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        String::from_utf8(content).expect("ASCII"),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont {base_font} /Encoding /WinAnsiEncoding >>"),
        named.to_owned(),
    ];
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    laminapdf_test_fixtures::classic_with_root(&refs, "")
}

/// A standard 14 font without `/Widths` takes the AFM metrics by its `/BaseFont`; the name read
/// through a reference is the same name (qpdf's `gen1.pdf` writes it so). Unread, it left every
/// glyph with no advance, so the whole line drew, and was measured, at one point.
#[test]
fn a_standard_14_font_named_through_a_reference_should_get_its_afm_widths() {
    let advances = |base_font: &str| {
        let (pages, _) = pages_text(base_font_page(base_font, "/Helvetica"));
        pages
            .first()
            .map(|page| page.glyphs.iter().map(|g| g.advance.0).collect::<Vec<f64>>())
            .expect("a page")
    };
    let direct = advances("/Helvetica");
    assert!(
        direct.iter().all(|w| *w > 0.0),
        "the direct name gives no widths: {direct:?}"
    );
    assert_eq!(advances("6 0 R"), direct);
}

/// Which characters the editing encoder offers for a page's font, given the codes the page uses
/// ("P" only): a subset (`ABCDEF+Name`) offers only those, a whole font any code it has a width
/// for. The name read through a reference must decide that as the name itself does.
#[test]
fn a_subset_named_through_a_reference_should_offer_only_the_codes_the_page_uses() {
    use laminapdf_cos::ObjRef;
    use laminapdf_text::Code;
    let offers = |base_font: &str, named: &str| {
        let doc = Document::open(base_font_page(base_font, named), OpenOptions::default()).expect("opens");
        let used = [Code {
            value: u32::from(b'P'),
            len: 1,
        }];
        let encoder = TextExtractor::new()
            .font_encoder(&doc, ObjRef::new(5, 0), &used)
            .expect("an encoder");
        (encoder.encode("P").is_ok(), encoder.encode("o").is_ok())
    };
    assert_eq!(
        offers("/ABCDEF+Helvetica", "/Unused"),
        (true, false),
        "a direct subset name"
    );
    assert_eq!(
        offers("6 0 R", "/ABCDEF+Helvetica"),
        (true, false),
        "the same name through a reference"
    );
    assert_eq!(
        offers("6 0 R", "/Helvetica"),
        (true, true),
        "a whole font through a reference"
    );
}

/// The inspector and the extraction read a font's `/Encoding` and `/ToUnicode` by one rule
/// (`laminapdf_model::SimpleEncoding`, `to_unicode_cmap`), so they agree on this font.
#[test]
fn the_inspector_and_extraction_should_read_an_indirect_base_encoding_alike() {
    let (pages, doc) = pages_text(indirect_base_encoding());
    let fonts = doc.pages().expect("pages").fonts().expect("fonts");
    let font = fonts.first().expect("a font");
    assert_eq!(
        (
            pages.first().map(PageText::lines),
            font.encoding.clone(),
            font.to_unicode
        ),
        (
            Some(vec!["é".to_owned()]),
            Some(laminapdf_model::FontEncoding::Named("WinAnsiEncoding".to_owned())),
            false
        )
    );
}

/// The page-space box around a quad's corners.
fn bounds(quad: &laminapdf_text::Quad) -> [f64; 4] {
    let xs = quad.iter().map(|p| p.x.get());
    let ys = quad.iter().map(|p| p.y.get());
    [
        xs.clone().fold(f64::INFINITY, f64::min),
        ys.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.fold(f64::NEG_INFINITY, f64::max),
    ]
}

#[test]
fn an_embedded_truetype_glyph_has_the_box_of_its_own_outline() {
    let sample = common::samples::latin();
    let (pages, _doc) = pages_text(sample.bytes);
    let glyphs: Vec<_> = pages.iter().flat_map(|p| p.glyphs.iter()).collect();
    let letters: Vec<_> = glyphs
        .iter()
        .filter(|g| g.text.chars().all(char::is_alphanumeric))
        .collect();
    assert_ne!(letters.len(), 0);
    for glyph in letters {
        let ink = glyph
            .ink
            .as_ref()
            .unwrap_or_else(|| panic!("{:?} has no ink box", glyph.text));
        let (ink, quad) = (bounds(ink), bounds(&glyph.quad));
        // A letter's ink is narrower than its em and sits inside the ascent and descent the
        // quad spans, give or take the overhang of an italic or an accent.
        assert!(ink[2] > ink[0] && ink[3] > ink[1], "{:?}: {ink:?}", glyph.text);
        assert!(
            ink[3] - ink[1] <= (quad[3] - quad[1]) * 1.6,
            "{:?}: {ink:?} in {quad:?}",
            glyph.text
        );
    }
}

#[test]
fn an_overhanging_glyph_has_ink_outside_its_advance_box() {
    let mut pdf = common::TestPdf::new();
    let key = pdf.add_font(common::font("NotoSans-Regular.ttf")).expect("font");
    pdf.line(key, 100.0, "fj").expect("line");
    let (bytes, _, _) = pdf.finish().expect("pdf");
    let (pages, _doc) = pages_text(bytes);
    let glyphs = &pages[0].glyphs;
    let boxes = |g: &laminapdf_text::Glyph| (bounds(g.ink.as_ref().expect("ink")), bounds(&g.quad));
    let (f_ink, f_quad) = boxes(&glyphs[0]);
    let (j_ink, j_quad) = boxes(&glyphs[1]);
    assert!(
        f_ink[2] > f_quad[2],
        "f reaches past its advance on the right: {f_ink:?} in {f_quad:?}"
    );
    assert!(
        j_ink[0] < j_quad[0],
        "j reaches past its advance on the left: {j_ink:?} in {j_quad:?}"
    );
}
