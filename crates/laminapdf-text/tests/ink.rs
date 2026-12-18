//! Glyph ink boxes (`Glyph::ink`, E12 plan §3.1), for each kind of font a glyph's outline is
//! read from: an embedded TrueType or OpenType program, a bare CFF program in a simple or a
//! Type 0 font, a Type 1 program, and a standard 14 font written by name (its AFM box).
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use laminapdf_cos::OpenOptions;
use laminapdf_model::Document;
use laminapdf_test_fixtures::fonts::{Type1Glyph, sfnt_table, type1_program};
use laminapdf_test_fixtures::{classic, fixture, stream_body};
use laminapdf_text::{Glyph, PageText, TextExtractor};

fn pages_text(bytes: Vec<u8>) -> Vec<PageText> {
    let doc = Document::open(bytes, OpenOptions::default()).expect("opens");
    let mut extractor = TextExtractor::new();
    let pages = doc.pages().expect("pages");
    pages
        .iter()
        .map(|page| extractor.page(&doc, &page).expect("extracts"))
        .collect()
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

/// A glyph's ink box and quad box, in page space.
fn boxes(glyph: &Glyph) -> ([f64; 4], [f64; 4]) {
    let ink = glyph
        .ink
        .as_ref()
        .unwrap_or_else(|| panic!("{:?} has no ink box", glyph.text));
    (bounds(ink), bounds(&glyph.quad))
}

/// `f` reaches past its advance on the right and `j` on the left, in Noto Sans and in
/// Times-Italic alike: the glyphs a mark beside the advance box must still take.
fn assert_f_and_j_overhang(glyphs: &[Glyph]) {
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

/// The two boxes agree to a hundredth of a point.
fn assert_same_box(a: [f64; 4], b: [f64; 4]) {
    assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 0.01), "{a:?} != {b:?}");
}

/// A page that shows `content` with one simple font, `/F1`: `font` (its dictionary entries
/// after `/Type /Font`), whose descriptor is object 6 with `descriptor` entries, and whose
/// program, if `program` holds one, is object 7: the stream's dictionary entries and bytes.
fn simple_font_page(content: &[u8], font: &str, descriptor: &str, program: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_vec(),
        stream_body("", content),
        format!("<< /Type /Font {font} /FontDescriptor 6 0 R >>").into_bytes(),
        format!(
            "<< /Type /FontDescriptor /FontName /Test /Flags 32 /FontBBox [-500 -500 1500 1500] /ItalicAngle 0 \
             /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 {descriptor} >>"
        )
        .into_bytes(),
    ];
    if let Some((dict, bytes)) = program {
        objects.push(stream_body(dict, bytes));
    }
    let bodies: Vec<&[u8]> = objects.iter().map(Vec::as_slice).collect();
    classic(&bodies, &format!("<< /Size {} /Root 1 0 R >>", objects.len() + 1))
}

#[test]
fn an_embedded_truetype_glyph_has_the_box_of_its_own_outline() {
    let sample = common::samples::latin();
    let pages = pages_text(sample.bytes);
    let letters: Vec<_> = pages
        .iter()
        .flat_map(|p| p.glyphs.iter())
        .filter(|g| g.text.chars().all(char::is_alphanumeric))
        .collect();
    assert_ne!(letters.len(), 0);
    for glyph in letters {
        let (ink, quad) = boxes(glyph);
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

/// `fj` in a Type 0 font with the embedded program of `font` (a `fixtures/fonts/` file).
fn type0_fj(font: &str) -> Vec<Glyph> {
    let mut pdf = common::TestPdf::new();
    let key = pdf.add_font(common::font(font)).expect("font");
    pdf.line(key, 100.0, "fj").expect("line");
    let (bytes, _, _) = pdf.finish().expect("pdf");
    pages_text(bytes).swap_remove(0).glyphs
}

#[test]
fn a_truetype_glyph_in_a_type0_font_has_ink_outside_its_advance_box() {
    assert_f_and_j_overhang(&type0_fj("NotoSans-Regular.ttf"));
}

#[test]
fn a_bare_cff_glyph_in_a_type0_font_has_ink_outside_its_advance_box() {
    assert_f_and_j_overhang(&type0_fj("NotoSans-Regular.otf"));
}

/// Noto Sans' `f` and `j` (codes 102 and 106 in `WinAnsiEncoding`) at 100 points from (10, 50), in a
/// simple font whose program is `program`.
fn noto_fj(program: (&str, &[u8])) -> Vec<Glyph> {
    let widths = "/FirstChar 102 /LastChar 106 /Widths [301 0 0 0 260]";
    let page = simple_font_page(
        b"BT /F1 100 Tf 10 50 Td (fj) Tj ET",
        &format!("/Subtype /Type1 /BaseFont /Test /Encoding /WinAnsiEncoding {widths}"),
        "/FontFile3 7 0 R",
        Some(program),
    );
    pages_text(page).swap_remove(0).glyphs
}

#[test]
fn a_bare_cff_glyph_in_a_simple_font_has_the_box_of_its_outline() {
    let otf = fixture("fonts/NotoSans-Regular.otf");
    let cff = noto_fj(("/Subtype /Type1C", &sfnt_table(&otf, b"CFF ")));
    assert_f_and_j_overhang(&cff);
    // The same outlines read through skrifa, from the whole OpenType program: the bare CFF
    // program is read in the same units.
    let open_type = noto_fj(("/Subtype /OpenType", &otf));
    for (bare, whole) in cff.iter().zip(&open_type) {
        assert_same_box(boxes(bare).0, boxes(whole).0);
    }
}

#[test]
fn a_type1_glyph_has_the_box_of_its_outline() {
    let (program, length1, length2) = type1_program(
        "Test",
        &[Type1Glyph {
            name: "f",
            advance: 300,
            ink: [-100, -200, 500, 700],
        }],
        &[],
    );
    let page = simple_font_page(
        b"BT /F1 10 Tf 20 50 Td (f) Tj ET",
        "/Subtype /Type1 /BaseFont /Test /FirstChar 102 /LastChar 102 /Widths [300]",
        "/FontFile 7 0 R",
        Some((&format!("/Length1 {length1} /Length2 {length2} /Length3 0"), &program)),
    );
    let glyphs = pages_text(page).swap_remove(0).glyphs;
    let (ink, quad) = boxes(&glyphs[0]);
    // Page space runs down from the top of the 200-point page.
    assert_same_box(ink, [19.0, 143.0, 25.0, 152.0]);
    assert!(ink[2] > quad[2], "past the 3-point advance: {ink:?} in {quad:?}");
}

#[test]
fn a_standard_14_glyph_has_its_afm_box() {
    let page = simple_font_page(
        b"BT /F1 10 Tf 20 50 Td (fj) Tj ET",
        "/Subtype /Type1 /BaseFont /Times-Italic /Encoding /WinAnsiEncoding",
        "",
        None,
    );
    let glyphs = pages_text(page).swap_remove(0).glyphs;
    assert_f_and_j_overhang(&glyphs);
    // Times-Italic.afm: `N f ; B -147 -207 424 678`, at 10 points from (20, 50), in page
    // space, which runs down from the top of the 200-point page.
    assert_same_box(boxes(&glyphs[0]).0, [18.53, 143.22, 24.24, 152.07]);
}

/// A Type 1 program whose own encoding puts `f` at code 65, where `/StandardEncoding` has `A`,
/// shown as code 65 at 10 points from (20, 50); the font dictionary's encoding entries are
/// `encoding`. Returns the glyph's ink box.
fn code_65_ink(encoding: &str) -> [f64; 4] {
    let (program, length1, length2) = type1_program(
        "Test",
        &[
            Type1Glyph {
                name: "A",
                advance: 600,
                ink: [0, 0, 600, 700],
            },
            Type1Glyph {
                name: "f",
                advance: 300,
                ink: [-100, -200, 500, 700],
            },
        ],
        &[(65, "f")],
    );
    let page = simple_font_page(
        b"BT /F1 10 Tf 20 50 Td (A) Tj ET",
        &format!("/Subtype /Type1 /BaseFont /Test {encoding} /FirstChar 65 /LastChar 65 /Widths [300]"),
        "/FontFile 7 0 R",
        Some((&format!("/Length1 {length1} /Length2 {length2} /Length3 0"), &program)),
    );
    boxes(&pages_text(page).swap_remove(0).glyphs[0]).0
}

/// With no `/Encoding`, a code's glyph is the one the program's own encoding gives it, the
/// implicit base encoding of an embedded program (ISO 32000-2 §9.6.5.1), not the
/// `/StandardEncoding` name the text is read by.
#[test]
fn a_type1_code_the_font_doesnt_name_takes_the_programs_own_glyph() {
    assert_same_box(code_65_ink(""), [19.0, 143.0, 25.0, 152.0]);
}

/// A named base encoding names the glyph itself, so its name picks the glyph.
#[test]
fn a_type1_code_a_named_encoding_names_takes_that_glyph() {
    assert_same_box(code_65_ink("/Encoding /WinAnsiEncoding"), [20.0, 143.0, 26.0, 150.0]);
}

/// A CID-keyed CFF (Noto Sans SC, as the builder subsets it): the CID finds its glyph through
/// the charset, so the ink is the size of the character's own outline in the original font.
#[test]
fn a_cid_keyed_cff_glyph_has_the_box_of_its_outline() {
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::DrawSettings;
    use skrifa::raw::model::pen::ControlBoundsPen;
    use skrifa::{FontRef, MetadataProvider};

    let bytes = fixture("fonts/NotoSansSC-Regular.otf");
    let font = FontRef::new(&bytes).expect("font");
    let mut pen = ControlBoundsPen::new();
    let gid = font.charmap().map('中').expect("中 is in the subset");
    font.outline_glyphs()
        .get(gid)
        .expect("outline")
        .draw(
            DrawSettings::unhinted(Size::new(100.0), LocationRef::default()),
            &mut pen,
        )
        .expect("draws");
    let outline = pen.bounding_box().expect("ink");

    let mut pdf = common::TestPdf::new();
    let key = pdf.add_font(common::font("NotoSansSC-Regular.otf")).expect("font");
    pdf.line(key, 100.0, "中").expect("line");
    let (bytes, _, _) = pdf.finish().expect("pdf");
    let (ink, _) = boxes(&pages_text(bytes).swap_remove(0).glyphs[0]);
    let size = |b: [f64; 4]| [b[2] - b[0], b[3] - b[1]];
    let expected = [outline.x_max - outline.x_min, outline.y_max - outline.y_min].map(f64::from);
    let found = size(ink);
    assert!(
        found.iter().zip(&expected).all(|(a, b)| (a - b).abs() < 0.01),
        "{found:?} != {expected:?}"
    );
}
