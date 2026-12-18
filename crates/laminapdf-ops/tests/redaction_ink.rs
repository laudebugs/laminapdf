//! `redaction_selection` takes a glyph whose ink meets a mark, though its advance box doesn't
//! (E12 plan §3.1), in each kind of font the extractor reads ink from: a standard 14 font by
//! name, an embedded Type 1 program, a bare CFF program in a simple font, and embedded TrueType
//! and CFF programs in Type 0 fonts. `text-type0.pdf`'s names also go when applied. The
//! fixtures are written here (`UPDATE_GOLDEN=1` rewrites them).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{classic, fixture, fixtures_dir, open, stream_body};
use laminapdf_build::{AnnotationAppearances, BuildOptions, Builder, PageSize};
use laminapdf_model::{PageId, PointPt, Pt, UserSpacePoint, UserSpaceRect};
use laminapdf_ops::{Document, RedactArea, redaction_selection};
use laminapdf_save::{Save as _, SaveOptions, XrefKind};
use laminapdf_test_fixtures::fonts::{Type1Glyph, sfnt_table, type1_program};
use laminapdf_text::{Font, PageText, TextExtractor};

/// The size the overhanging glyphs are drawn at, so their ink reaches a point or more past
/// their advance.
const BIG: f64 = 40.0;

/// `f` at 40 points on three lines, each in a simple font of another kind: Times-Italic by
/// name (`/F1`), a Type 1 program whose `f` overhangs its advance by 0.2 em either side (`/F2`)
/// and Noto Sans' CFF program as `/Type1C` (`/F3`).
fn ink_simple() -> Vec<u8> {
    let (type1, length1, length2) = type1_program(
        "LaminaInk",
        &[Type1Glyph {
            name: "f",
            advance: 300,
            ink: [-200, -100, 500, 700],
        }],
        &[],
    );
    let otf = fixture("fonts/NotoSans-Regular.otf");
    let noto = Font::from_bytes(otf.clone()).unwrap();
    let f_width = noto.advance(noto.glyph_for('f').unwrap()).unwrap();
    let descriptor = |name: &str, file: &str| {
        format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [-500 -500 1500 1500] /ItalicAngle 0 \
             /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 {file} >>"
        )
        .into_bytes()
    };
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 9 0 R >> >> >>"
            .to_vec(),
        stream_body(
            "",
            format!("BT /F1 {BIG} Tf 100 700 Td (f) Tj /F2 {BIG} Tf 0 -100 Td (f) Tj /F3 {BIG} Tf 0 -100 Td (f) Tj ET")
                .as_bytes(),
        ),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /LaminaInk /FirstChar 102 /LastChar 102 /Widths [300] /FontDescriptor 7 0 R >>"
            .to_vec(),
        descriptor("LaminaInk", "/FontFile 8 0 R"),
        stream_body(&format!("/Length1 {length1} /Length2 {length2} /Length3 0"), &type1),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /NotoSans-Regular /Encoding /WinAnsiEncoding /FirstChar 102 /LastChar 102 /Widths [{f_width}] /FontDescriptor 10 0 R >>"
        )
        .into_bytes(),
        descriptor("NotoSans-Regular", "/FontFile3 11 0 R"),
        stream_body("/Subtype /Type1C", &sfnt_table(&otf, b"CFF ")),
    ];
    let bodies: Vec<&[u8]> = objects.iter().map(Vec::as_slice).collect();
    classic(&bodies, &format!("<< /Size {} /Root 1 0 R >>", objects.len() + 1))
}

/// Noto Sans in Type 0 fonts with Identity-H and a ToUnicode CMap, as Lamina PDF's builder
/// embeds them: from the TrueType program (`CIDFontType2`), then from the OpenType one with
/// CFF outlines (`CIDFontType0`, `/FontFile3 /CIDFontType0C`). Each draws `f` at 40 points,
/// then a line naming `SECRET-type0-1` (TrueType) or `SECRET-type0-2` (CFF) at 12.
fn type0() -> Vec<u8> {
    let options = BuildOptions::default()
        .with_id(*b"lamina-redact-t0")
        .with_producer("lamina redaction fixtures")
        .with_creation_date("D:20261218120000Z".parse().unwrap())
        .with_compress(false);
    let mut b = Builder::new(options);
    let truetype = b
        .font(Font::from_bytes(fixture("fonts/NotoSans-Regular.ttf")).unwrap())
        .unwrap();
    let cff = b
        .font(Font::from_bytes(fixture("fonts/NotoSans-Regular.otf")).unwrap())
        .unwrap();
    let mut page = b.page(PageSize::LETTER);
    let s = page.surface();
    let at = PointPt::from_points;
    s.text("f", &truetype, Pt::new(BIG), at(100.0, 100.0)).unwrap();
    s.text("f", &cff, Pt::new(BIG), at(100.0, 200.0)).unwrap();
    s.text("Name: SECRET-type0-1 here", &truetype, Pt::new(12.0), at(100.0, 300.0))
        .unwrap();
    s.text("Name: SECRET-type0-2 here", &cff, Pt::new(12.0), at(100.0, 340.0))
        .unwrap();
    page.finish().unwrap();
    let mut doc = b.finish().unwrap();
    let mut out = Vec::new();
    doc.save(&mut out, &SaveOptions::new().with_xref(XrefKind::Classic))
        .unwrap();
    out
}

type Fixture = (&'static str, fn() -> Vec<u8>, &'static str);

const FIXTURES: [Fixture; 2] = [
    ("text-ink", ink_simple, ""),
    ("text-type0", type0, "SECRET-type0-1 SECRET-type0-2"),
];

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
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            let dir = fixtures_dir().join("redaction");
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

fn page_text(doc: &Document) -> PageText {
    let pages = doc.pages().unwrap();
    TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap()
}

/// The user-space box around page-space corners.
fn user_box(text: &PageText, quad: &laminapdf_text::Quad) -> [f64; 4] {
    let points: Vec<UserSpacePoint> = quad.iter().map(|&p| text.frame.to_user_space(p)).collect();
    let (xs, ys) = (points.iter().map(|p| p.x), points.iter().map(|p| p.y));
    [
        xs.clone().fold(f64::INFINITY, f64::min),
        ys.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.fold(f64::NEG_INFINITY, f64::max),
    ]
}

/// Beside glyph `index`'s advance box on the right, over its ink only; and just past its ink.
fn past_the_advance(doc: &Document, index: usize) -> (RedactArea, RedactArea) {
    let text = page_text(doc);
    let glyph = &text.glyphs[index];
    let quad = user_box(&text, &glyph.quad);
    let ink = user_box(&text, glyph.ink.as_ref().unwrap());
    assert!(
        ink[2] > quad[2] + 0.5,
        "{:?}'s ink {ink:?} ends past {quad:?}",
        glyph.text
    );
    let middle = f64::midpoint(ink[1], ink[3]);
    let area = |x0: f64, x1: f64| RedactArea::area(UserSpaceRect::from_corners(x0, middle - 1.0, x1, middle + 1.0));
    (area(quad[2] + 0.2, ink[2] - 0.2), area(ink[2] + 0.5, ink[2] + 3.0))
}

/// The indices of the glyphs a mark over `area` takes.
fn taken(doc: &Document, area: RedactArea) -> Vec<usize> {
    let selection = redaction_selection(doc, &first_page(doc), &[area]).unwrap();
    selection.glyphs.iter().map(|g| g.index).collect()
}

/// Glyph `index` is taken by a mark that meets only its ink, and not by one just past it.
fn assert_taken_by_its_ink(name: &str, index: usize) {
    let doc = doc(name);
    let (over_ink, past_ink) = past_the_advance(&doc, index);
    assert_eq!(
        (taken(&doc, over_ink), taken(&doc, past_ink)),
        (vec![index], vec![]),
        "{name}, glyph {index}"
    );
}

#[test]
fn a_standard_14_glyph_is_taken_by_its_afm_ink() {
    assert_taken_by_its_ink("text-ink", 0);
}

#[test]
fn a_type1_glyph_is_taken_by_its_ink() {
    assert_taken_by_its_ink("text-ink", 1);
}

#[test]
fn a_bare_cff_glyph_in_a_simple_font_is_taken_by_its_ink() {
    assert_taken_by_its_ink("text-ink", 2);
}

#[test]
fn a_truetype_glyph_in_a_type0_font_is_taken_by_its_ink() {
    assert_taken_by_its_ink("text-type0", 0);
}

#[test]
fn a_bare_cff_glyph_in_a_type0_font_is_taken_by_its_ink() {
    assert_taken_by_its_ink("text-type0", 1);
}

/// Applying marks over the names in `text-type0.pdf` takes them out of both Type 0 fonts'
/// lines, and the words around them stay.
#[cfg(laminapdf_unstable_redaction)]
mod apply {
    use laminapdf_ops::{ApplyRedactions, MarkRedaction, Op, Origin};

    use super::*;

    /// The quads of the glyphs that spell `word`, in `/QuadPoints` order.
    fn quads_of(doc: &Document, word: &str) -> Vec<[UserSpacePoint; 4]> {
        let text = page_text(doc);
        let joined: String = text.glyphs.iter().map(|g| g.text.as_str()).collect();
        let start = joined[..joined.find(word).unwrap()].chars().count();
        text.glyphs[start..start + word.chars().count()]
            .iter()
            .map(|g| {
                let [a, b, c, d] = g.quad.map(|p| text.frame.to_user_space(p));
                [d, c, a, b]
            })
            .collect()
    }

    #[test]
    fn the_names_go_from_both_type0_fonts_and_their_lines_stay() {
        let mut doc = doc("text-type0");
        let page = first_page(&doc);
        let marks: Vec<Op> = ["SECRET-type0-1", "SECRET-type0-2"]
            .into_iter()
            .map(|name| MarkRedaction::new(page.clone(), RedactArea::text(quads_of(&doc, name))).into())
            .collect();
        let marks = doc.apply_all(Origin::Local, marks).unwrap().created_annotations;
        doc.apply_all(Origin::Local, [ApplyRedactions::new(marks, Vec::new()).into()])
            .unwrap();
        let after: String = page_text(&doc).glyphs.iter().map(|g| g.text.as_str()).collect();
        assert!(!after.contains("SECRET"), "{after}");
        assert_eq!(
            after.matches("Name:").count() + after.matches("here").count(),
            4,
            "{after}"
        );
    }
}
