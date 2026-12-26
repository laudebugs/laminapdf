//! `ApplyRedactions` on the page's text (E12 plan §3.1, §3.2, §3.7), behind
//! `--cfg laminapdf_unstable_redaction` until redaction is complete: the glyphs the marks take leave every
//! content stream, the rest of each line is laid out again so no position holds the removed
//! width (two files that differ only in a name's width give the same content), the overlay is a
//! stream of its own, and the applied marks go. The text fixtures of `fixtures/redaction/` are
//! written here (`UPDATE_GOLDEN=1` rewrites them).
#![cfg(laminapdf_unstable_redaction)]
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests: a panic is a test failure"
)]
#![allow(
    clippy::format_push_string,
    clippy::format_collect,
    clippy::needless_pass_by_value,
    reason = "test builders: clarity over allocations"
)]

mod common;

use common::{classic_with_root, fixture, fixtures_dir, open, stream_body};
use laminapdf_build::AnnotationAppearances;
use laminapdf_content::{ContentOps, ContentOwner};
use laminapdf_model::{AnnotId, PageId, UserSpacePoint, UserSpaceRect};
use laminapdf_ops::{ApplyRedactions, Document, MarkRedaction, Op, Origin, RedactArea, RedactLook};
use laminapdf_save::{ConstraintKind, SavePlanner};
use laminapdf_text::TextExtractor;

/// A page of US Letter with `content` drawn in Helvetica (`/F1`, not embedded), `resources`
/// added to the page's and objects from 5 on given by `extra`.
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

/// The width of `text` in Helvetica at 12 points, as Lamina PDF measures it.
fn width(text: &str) -> f64 {
    let doc = open(&page(format!("BT /F1 12 Tf 0 0 Td ({text}) Tj ET").as_bytes(), "", &[]));
    let pages = doc.pages().unwrap();
    let glyphs = TextExtractor::new().page(&doc, &pages.get(0).unwrap()).unwrap().glyphs;
    glyphs.iter().map(|g| g.advance.0).sum()
}

/// The names the width pairs redact: one word each, so an area over the first letter takes
/// the whole name in both.
const SHORT: &str = "Jo";
const LONG: &str = "Bartholomew";

/// A left-aligned paragraph of three lines at x = 72, the middle one naming `name`.
fn width_pair(name: &str) -> Vec<u8> {
    page(
        format!(
            "BT /F1 12 Tf 14 TL 72 700 Td (The patient was seen on the ward today.) Tj T* (Name: ) Tj ({name}) Tj ( born in Leeds, seen twice.) Tj T* (Discharged home with advice to rest.) Tj ET"
        )
        .as_bytes(),
        "",
        &[],
    )
}

/// The same paragraph justified to 468 points: each line's word spacing (`Tw`) fills it, and
/// the middle line is kerned with a `TJ`.
fn justified(name: &str) -> Vec<u8> {
    let lines = [
        "The patient was seen on the ward today.".to_owned(),
        format!("Name: {name} born in Leeds, seen twice."),
        "Discharged home with advice to rest.".to_owned(),
    ];
    let tw = |line: &str| (468.0 - width(line)) / f64::from(u32::try_from(line.matches(' ').count()).unwrap());
    let mut content = String::from("BT /F1 12 Tf 72 700 Td ");
    for (k, line) in lines.iter().enumerate() {
        if k > 0 {
            content.push_str("0 -14 Td ");
        }
        if k == 1 {
            content.push_str(&format!(
                "{:.4} Tw [(Na) 15 (me: {name} b) -10 (orn in Leeds, seen twice.)] TJ ",
                tw(line)
            ));
        } else {
            content.push_str(&format!("{:.4} Tw ({line}) Tj ", tw(line)));
        }
    }
    content.push_str("ET");
    page(content.as_bytes(), "", &[])
}

/// One visual line in three text objects: the name's object and the one after it are placed
/// absolutely, where the name before them ended.
fn split_bt(name: &str) -> Vec<u8> {
    let after = 72.0 + width("Name: ") + width(name);
    page(
        format!(
            "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (Name: ) Tj ET BT /F1 12 Tf {:.4} 700 Td ({name}) Tj ET BT /F1 12 Tf {after:.4} 700 Td ( was born in Leeds.) Tj ET BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET",
            72.0 + width("Name: ")
        )
        .as_bytes(),
        "",
        &[],
    )
}

/// Three lines aligned by `edge` (`centre` round x = 306, `right` to x = 540), the middle one
/// naming `name`.
fn aligned(name: &str, edge: &str) -> Vec<u8> {
    let lines = [
        "A heading of some length".to_owned(),
        format!("Prepared for {name} today"),
        "Second edition".to_owned(),
    ];
    let mut content = String::from("BT /F1 12 Tf ");
    for (k, line) in lines.iter().enumerate() {
        let x = match edge {
            "centre" => 306.0 - width(line) / 2.0,
            _ => 540.0 - width(line),
        };
        let y = 700.0 - 14.0 * f64::from(u32::try_from(k).unwrap());
        content.push_str(&format!("1 0 0 1 {x:.4} {y} Tm ({line}) Tj "));
    }
    content.push_str("ET");
    page(content.as_bytes(), "", &[])
}

/// Right-to-left text right-aligned to x = 540: Helvetica's lower-case codes read through a
/// `/ToUnicode` map as Hebrew letters, in visual order as files draw them.
fn rtl(name: &str) -> Vec<u8> {
    let lines = [
        "abc defg hij".to_owned(),
        format!("klm {name} nop"),
        "qrs tuv".to_owned(),
    ];
    let mut content = String::from("BT /F2 12 Tf ");
    for (k, line) in lines.iter().enumerate() {
        let x = 540.0 - width(line);
        let y = 700.0 - 14.0 * f64::from(u32::try_from(k).unwrap());
        content.push_str(&format!("1 0 0 1 {x:.4} {y} Tm ({line}) Tj "));
    }
    content.push_str("ET");
    page(content.as_bytes(), HEBREW_FONTS, &[hebrew_cmap()])
}

/// Helvetica as `/F1`, and as `/F2` read through the Hebrew `/ToUnicode` map (object 5).
const HEBREW_FONTS: &str = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /F2 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /ToUnicode 5 0 R >> >>";

/// A `/ToUnicode` stream reading Helvetica's lower-case codes as Hebrew letters (`a` → U+05D0).
fn hebrew_cmap() -> String {
    String::from_utf8(stream_body(
        "",
        b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Hebrew def 1 begincodespacerange <00> <FF> endcodespacerange 1 beginbfrange <61> <7A> <05D0> endbfrange endcmap CMapName currentdict /CMap defineresource pop end end",
    ))
    .unwrap()
}

/// The right-to-left paragraph justified to 468 points (each line's `Tw` spreads it from x = 72
/// to x = 540), so its lines share both edges: a right-to-left line keeps its right edge, the
/// start of its writing, where a left-to-right one would keep its left.
fn rtl_justified() -> Vec<u8> {
    let lines = ["abc defg hij klmn", "klm wxyzwxyz nop qrs", "qrs tuv abcd efg"];
    let tw = |line: &str| (468.0 - width(line)) / f64::from(u32::try_from(line.matches(' ').count()).unwrap());
    let mut content = String::from("BT /F2 12 Tf ");
    for (k, line) in lines.iter().enumerate() {
        let y = 700.0 - 14.0 * f64::from(u32::try_from(k).unwrap());
        content.push_str(&format!("{:.4} Tw 1 0 0 1 72 {y} Tm ({line}) Tj ", tw(line)));
    }
    content.push_str("ET");
    page(content.as_bytes(), HEBREW_FONTS, &[hebrew_cmap()])
}

/// Two columns on one baseline: the name in the left one, at x = 72; the right one at x = 320.
fn columns(name: &str) -> Vec<u8> {
    page(
        format!(
            "BT /F1 12 Tf 72 700 Td (Left column first line) Tj 248 0 Td (Right column first line) Tj -248 -14 Td (Seen by {name} on) Tj 248 0 Td (Right column second) Tj -248 -14 Td (Left column last line) Tj 248 0 Td (Right column last line) Tj ET"
        )
        .as_bytes(),
        "",
        &[],
    )
}

/// Words placed one by one with `Td` from the start of each, as some producers write them: the
/// move after the name holds its width.
fn td_words(name: &str) -> Vec<u8> {
    page(
        format!(
            "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj 0 -14 Td (Name:) Tj {:.4} 0 Td ({name}) Tj {:.4} 0 Td (born in Leeds.) Tj {:.4} -14 Td (A line below it, in the same paragraph.) Tj ET",
            width("Name: "),
            width(&format!("{name} ")),
            -(width("Name: ") + width(&format!("{name} ")))
        )
        .as_bytes(),
        "",
        &[],
    )
}

/// White text on the page (`1 g`): a failed redaction's hidden name.
fn white() -> Vec<u8> {
    page(
        b"BT /F1 12 Tf 72 700 Td (Visible words ) Tj 1 g (SECRET-white-1) Tj 0 g ( and more) Tj ET",
        "",
        &[],
    )
}

/// An unknown operator inside `BX … EX`, beside a name.
fn bx_ex() -> Vec<u8> {
    page(
        b"BX 1 2 bogus EX BT /F1 12 Tf 72 700 Td (Name: SECRET-bx-1 here) Tj BX /Q 3 alsobogus EX ET",
        "",
        &[],
    )
}

type Fixture = (&'static str, fn() -> Vec<u8>, &'static str);

const FIXTURES: [Fixture; 18] = [
    ("text-rtl-justified", rtl_justified, ""),
    ("text-td-words-a", || td_words(SHORT), ""),
    ("text-td-words-b", || td_words(LONG), ""),
    ("width-a", || width_pair(SHORT), ""),
    ("width-b", || width_pair(LONG), ""),
    ("text-justified-a", || justified(SHORT), ""),
    ("text-justified-b", || justified(LONG), ""),
    ("text-split-bt-a", || split_bt(SHORT), ""),
    ("text-split-bt-b", || split_bt(LONG), ""),
    ("text-centred-a", || aligned(SHORT, "centre"), ""),
    ("text-centred-b", || aligned(LONG, "centre"), ""),
    ("text-right-a", || aligned(SHORT, "right"), ""),
    ("text-right-b", || aligned(LONG, "right"), ""),
    ("text-rtl-a", || rtl("wx"), ""),
    ("text-rtl-b", || rtl("wxyzwxyz"), ""),
    ("text-columns", || columns(LONG), ""),
    ("text-white", white, "SECRET-white-1"),
    ("bx-ex", bx_ex, "SECRET-bx-1"),
];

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

/// The glyphs of the page, read again.
fn glyphs(doc: &Document) -> Vec<laminapdf_text::Glyph> {
    let pages = doc.pages().unwrap();
    TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap().glyphs
}

/// The page's text, glyph by glyph.
fn page_text(doc: &Document) -> String {
    glyphs(doc).iter().map(|g| g.text.as_str()).collect()
}

/// The quads of the glyphs that spell `word` on the page (one character per glyph), in
/// `/QuadPoints` order: what a text selection gives a mark.
fn quads_of(doc: &Document, word: &str) -> Vec<[UserSpacePoint; 4]> {
    let pages = doc.pages().unwrap();
    let text = TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap();
    let all: Vec<&str> = text.glyphs.iter().map(|g| g.text.as_str()).collect();
    let joined: String = all.concat();
    let start = joined.find(word).unwrap_or_else(|| panic!("{word} not on the page"));
    let first = joined[..start].chars().count();
    text.glyphs[first..first + word.chars().count()]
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

/// Marks `areas` (accepted marks need no review state to be applied by ID), then applies them.
fn mark_and_apply(doc: &mut Document, areas: Vec<RedactArea>) -> laminapdf_ops::Result<Vec<AnnotId>> {
    let marks = mark(doc, areas, RedactLook::default());
    apply(doc, &marks).map(|()| marks)
}

fn mark(doc: &mut Document, areas: Vec<RedactArea>, look: RedactLook) -> Vec<AnnotId> {
    let page = first_page(doc);
    let ops: Vec<Op> = areas
        .into_iter()
        .map(|a| MarkRedaction::new(page.clone(), a).with_look(look.clone()).into())
        .collect();
    doc.apply_all(Origin::Local, ops).unwrap().created_annotations
}

fn apply(doc: &mut Document, marks: &[AnnotId]) -> laminapdf_ops::Result<()> {
    doc.apply_all(Origin::Local, [ApplyRedactions::new(marks.to_vec(), Vec::new()).into()])
        .map(|_| ())
}

/// Every content stream of the page, decoded and joined.
fn content(doc: &Document) -> Vec<u8> {
    let pages = doc.pages().unwrap();
    let page = pages.get(0).unwrap();
    ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone()))
        .unwrap()
        .source()
        .to_vec()
}

/// Whether `needle` is anywhere in `haystack`.
fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Whether the page's content still holds the codes of `name` in any form a string can take:
/// literal, and hexadecimal in either case.
fn content_holds(doc: &Document, name: &str) -> bool {
    let bytes = content(doc);
    let hex: String = name.bytes().map(|b| format!("{b:02X}")).collect();
    holds(&bytes, name.as_bytes()) || holds(&bytes, hex.as_bytes()) || holds(&bytes, hex.to_lowercase().as_bytes())
}

mod removal {
    use super::*;

    #[test]
    fn a_text_mark_takes_the_name_out_of_every_content_stream_and_the_text() {
        let mut doc = doc("width-b");
        let quads = quads_of(&doc, LONG);
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        assert!(!content_holds(&doc, LONG));
        assert!(!page_text(&doc).contains(LONG));
        assert!(
            page_text(&doc).contains("born in Leeds"),
            "{}\n{}",
            page_text(&doc),
            String::from_utf8_lossy(&content(&doc))
        );
    }

    #[test]
    fn white_text_goes_like_any_other() {
        let mut doc = doc("text-white");
        let quads = quads_of(&doc, "SECRET-white-1");
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        assert!(!content_holds(&doc, "SECRET-white-1"));
        assert!(page_text(&doc).contains("Visible words"));
    }

    #[test]
    fn a_type3_glyph_goes_and_the_others_stay() {
        let mut doc = doc("text-type3");
        assert_eq!(glyphs(&doc).len(), 3);
        // Over the middle glyph's bar only.
        mark_and_apply(&mut doc, vec![area(131.0, 520.0, 133.0, 530.0)]).unwrap();
        let left: Vec<f64> = glyphs(&doc).iter().map(|g| g.origin.x).collect();
        assert_eq!(left.len(), 2, "{left:?}");
    }

    /// Invisible text over a scan: the name goes, and what stays keeps its place over the
    /// scan's ink, since moving it would take it further from what it reads (§3.2).
    #[test]
    fn invisible_text_over_a_scan_goes_and_the_rest_keeps_its_place() {
        let mut doc = doc("text-ocr-misaligned");
        let before: Vec<(String, f64)> = glyphs(&doc)
            .iter()
            .filter(|g| g.text != " ")
            .map(|g| (g.text.clone(), g.origin.x))
            .collect();
        let quads = quads_of(&doc, "SECRET-ocr-1");
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        assert!(!content_holds(&doc, "SECRET-ocr-1"));
        let after: Vec<(String, f64)> = glyphs(&doc)
            .iter()
            .filter(|g| g.text != " ")
            .map(|g| (g.text.clone(), g.origin.x))
            .collect();
        let filed: Vec<&(String, f64)> = before.iter().filter(|(t, _)| "filed".contains(t.as_str())).collect();
        assert_eq!(after.iter().collect::<Vec<_>>(), filed[filed.len() - 5..].to_vec());
    }

    #[test]
    fn replacement_text_of_marked_content_holding_a_removed_glyph_goes() {
        let bytes = page(
            b"BT /F1 12 Tf 72 700 Td /Span << /ActualText (SECRET-alt-1) /Alt (SECRET-alt-1) >> BDC (SECRET-alt-1) Tj EMC ( stays) Tj ET",
            "",
            &[],
        );
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        let quads = quads_of(&doc, "SECRET-alt-1");
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        assert!(
            !content_holds(&doc, "SECRET-alt-1"),
            "{}",
            String::from_utf8_lossy(&content(&doc))
        );
        assert!(page_text(&doc).contains("stays"));
    }

    /// A text object after the rewritten one that draws with the word spacing the rewritten one
    /// set keeps it: the rewrite leaves the spacing at 0, so the later object sets it itself.
    #[test]
    fn text_after_a_rewritten_object_keeps_the_spacing_it_inherited() {
        let bytes = page(
            b"BT /F1 12 Tf 3 Tw 72 700 Td (Name: SECRET-tw-1 here) Tj ET BT /F1 12 Tf 72 650 Td (a b c d e) Tj ET",
            "",
            &[],
        );
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        let below = |doc: &Document| -> Vec<f64> {
            glyphs(doc)
                .iter()
                .filter(|g| g.origin.y < 660.0)
                .map(|g| g.origin.x)
                .collect()
        };
        let before = below(&doc);
        let quads = quads_of(&doc, "SECRET-tw-1");
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        assert_eq!(below(&doc), before);
    }

    #[test]
    fn unknown_operators_on_an_edited_page_go() {
        let mut doc = doc("bx-ex");
        let quads = quads_of(&doc, "SECRET-bx-1");
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        let bytes = content(&doc);
        assert!(!holds(&bytes, b"bogus") && !holds(&bytes, b"alsobogus"));
        assert!(!content_holds(&doc, "SECRET-bx-1"));
    }

    #[test]
    fn the_applied_marks_leave_the_file_and_the_others_stay() {
        let mut doc = doc("width-b");
        let quads = quads_of(&doc, LONG);
        let page = first_page(&doc);
        let kept = doc
            .apply_all(
                Origin::Local,
                [MarkRedaction::new(page, area(72.0, 650.0, 100.0, 660.0)).into()],
            )
            .unwrap()
            .created_annotations;
        let applied = mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        let marks: Vec<AnnotId> = laminapdf_ops::redaction_marks(&doc)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(marks, kept);
        assert!(!marks.contains(&applied[0]));
    }

    #[test]
    fn a_mark_that_is_gone_or_not_a_mark_is_refused() {
        let mut doc = doc("width-b");
        let err = apply(&mut doc, &["a99.0".parse().unwrap()]).unwrap_err();
        assert_eq!(err.code(), "redaction-mark-missing");
    }

    #[test]
    fn the_overlay_is_a_stream_of_its_own_tagged_as_an_artifact() {
        let mut doc = doc("width-b");
        let quads = quads_of(&doc, LONG);
        let mut look = RedactLook::default();
        look.overlay_text = Some("Redacted".to_owned());
        let marks = mark(&mut doc, vec![RedactArea::text(quads)], look);
        apply(&mut doc, &marks).unwrap();
        let bytes = content(&doc);
        let text = String::from_utf8_lossy(&bytes);
        let overlay = text.rfind("/Artifact BMC").unwrap();
        // The box is the 2 em placeholder (24 points at 12), not the name's width.
        let corners: Vec<f64> = text[overlay..]
            .lines()
            .filter(|l| l.ends_with(" m") || l.ends_with(" l"))
            .take(2)
            .map(|l| l.split(' ').next().unwrap().parse().unwrap())
            .collect();
        assert!((corners[1] - corners[0] - 24.0).abs() < 1e-6, "{corners:?}");
        assert!(text[overlay..].contains(" re W n") || text[overlay..].contains("W n"));
        assert!(text[overlay..].contains("(Redacted) Tj"));
    }
}

mod positions {
    use super::*;

    /// Applies a mark over the name of fixture `name` (a text mark, or an area over its first
    /// letter) and returns the page's content.
    fn applied(name: &str, word: &str, text_mark: bool) -> Vec<u8> {
        let mut doc = doc(name);
        let squeezed = |t: String| t.split_whitespace().collect::<String>();
        let kept = squeezed(page_text(&doc).replacen(word, "", 1));
        let quads = quads_of(&doc, word);
        let area_mark = {
            let first = quads[0];
            let xs = first.map(|p| p.x);
            let ys = first.map(|p| p.y);
            let lo = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
            let hi = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
            area(lo(xs) + 1.0, lo(ys) + 2.0, hi(xs) - 1.0, hi(ys) - 2.0)
        };
        let mark = if text_mark { RedactArea::text(quads) } else { area_mark };
        mark_and_apply(&mut doc, vec![mark]).unwrap();
        assert!(!content_holds(&doc, word), "{name}: {word} is still in the content");
        // Only the name went: the rest of the page is still there, in the same order.
        assert_eq!(squeezed(page_text(&doc)), kept, "{name}");
        content(&doc)
    }

    /// The character and word spacing a content sets other than to 0: none may stay once a
    /// line's text is laid out again, since it held what the line's justification needed.
    fn spacing(bytes: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .split('\n')
            .flat_map(|l| l.split(" Tj ").map(str::trim).collect::<Vec<_>>())
            .filter(|l| (l.ends_with(" Tw") || l.ends_with(" Tc")) && !l.starts_with("0 "))
            .map(str::to_owned)
            .collect()
    }

    fn same_both_ways(pair: &str, short: &str, long: &str) {
        for text_mark in [true, false] {
            let a = applied(&format!("{pair}-a"), short, text_mark);
            let b = applied(&format!("{pair}-b"), long, text_mark);
            assert!(
                a == b,
                "{pair} ({}): the content differs\n{}\n---\n{}",
                if text_mark { "text mark" } else { "area mark" },
                String::from_utf8_lossy(&a),
                String::from_utf8_lossy(&b)
            );
        }
    }

    #[test]
    fn names_of_different_widths_give_the_same_content() {
        same_both_ways("width", SHORT, LONG);
    }

    #[test]
    fn a_justified_line_gives_the_same_content_and_keeps_no_spacing() {
        same_both_ways("text-justified", SHORT, LONG);
        for (name, word) in [
            ("text-justified-a", SHORT),
            ("text-justified-b", LONG),
            ("text-split-bt-b", LONG),
        ] {
            assert_eq!(spacing(&applied(name, word, true)), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn one_line_in_several_text_objects_gives_the_same_content() {
        same_both_ways("text-split-bt", SHORT, LONG);
    }

    #[test]
    fn words_placed_by_td_give_the_same_content() {
        same_both_ways("text-td-words", SHORT, LONG);
    }

    #[test]
    fn centred_right_aligned_and_right_to_left_lines_give_the_same_content() {
        same_both_ways("text-centred", SHORT, LONG);
        same_both_ways("text-right", SHORT, LONG);
        same_both_ways(
            "text-rtl",
            "\u{5E6}\u{5E7}",
            "\u{5E6}\u{5E7}\u{5E8}\u{5E9}\u{5E6}\u{5E7}\u{5E8}\u{5E9}",
        );
    }

    /// Where a paragraph shares both edges, a right-to-left line keeps its right edge (where its
    /// writing starts) and lets its left move; a left-to-right one would do the opposite.
    #[test]
    fn a_justified_right_to_left_line_keeps_its_right_edge() {
        let mut doc = doc("text-rtl-justified");
        let name = "\u{5E6}\u{5E7}\u{5E8}\u{5E9}\u{5E6}\u{5E7}\u{5E8}\u{5E9}";
        let quads = quads_of(&doc, name);
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        let line: Vec<laminapdf_text::Glyph> = glyphs(&doc)
            .into_iter()
            .filter(|g| (g.origin.y - 686.0).abs() < 0.5)
            .collect();
        let left = line.iter().map(|g| g.origin.x).fold(f64::INFINITY, f64::min);
        let right = line
            .iter()
            .map(|g| g.origin.x + g.advance.0)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((right - 540.0).abs() < 0.01, "right edge {right}");
        assert!(left > 72.5, "left edge {left} stayed");
    }

    #[test]
    fn the_next_column_does_not_move() {
        let mut doc = doc("text-columns");
        let before: Vec<(String, [f64; 2])> = glyphs(&doc)
            .iter()
            .filter(|g| g.origin.x >= 300.0)
            .map(|g| (g.text.clone(), [g.origin.x, g.origin.y]))
            .collect();
        let quads = quads_of(&doc, LONG);
        mark_and_apply(&mut doc, vec![RedactArea::text(quads)]).unwrap();
        let after: Vec<(String, [f64; 2])> = glyphs(&doc)
            .iter()
            .filter(|g| g.origin.x >= 300.0)
            .map(|g| (g.text.clone(), [g.origin.x, g.origin.y]))
            .collect();
        assert_eq!(before.len(), after.len(), "{before:?}\n{after:?}");
        for ((t0, p0), (t1, p1)) in before.iter().zip(&after) {
            assert_eq!(t0, t1);
            assert!(
                (p0[0] - p1[0]).abs() < 1e-3 && (p0[1] - p1[1]).abs() < 1e-3,
                "{t0} moved"
            );
        }
    }
}

mod undo {
    use super::*;
    use common::snapshot;

    #[test]
    fn undo_restores_the_overlay_and_redo_the_same_redaction() {
        let mut doc = doc("text-justified-b");
        let quads = quads_of(&doc, LONG);
        let marks = mark(&mut doc, vec![RedactArea::text(quads)], RedactLook::default());
        let before = snapshot(&doc);
        apply(&mut doc, &marks).unwrap();
        let after = snapshot(&doc);
        doc.undo().unwrap();
        assert_eq!(snapshot(&doc), before);
        doc.redo().unwrap();
        assert_eq!(snapshot(&doc), after);
    }
}

mod refusals {
    use super::*;

    fn reason(err: &laminapdf_ops::Error) -> &'static str {
        match err {
            laminapdf_ops::Error::RedactionIncomplete { reason, .. } => reason,
            other => panic!("{other}"),
        }
    }

    /// A page whose name is drawn by a form: the form is copied into the page for that
    /// drawing (E12g) and the name goes from the copy.
    #[test]
    fn a_mark_reaching_into_a_form_takes_the_name_from_a_copy() {
        let form = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 0 300 50] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>",
            b"BT /F1 12 Tf 10 10 Td (SECRET-form-1) Tj ET",
        ))
        .unwrap();
        let bytes = page(b"q 1 0 0 1 72 690 cm /Fm0 Do Q", "/XObject << /Fm0 5 0 R >>", &[form]);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        mark_and_apply(&mut doc, vec![area(80.0, 695.0, 120.0, 710.0)]).unwrap();
        assert!(!content_holds(&doc, "SECRET-form-1"));
        assert!(!page_text(&doc).contains("SECRET-form-1"));
    }

    /// A form that draws only a box is copied too; the box itself stays until paths are cut
    /// (E12h).
    #[test]
    fn a_mark_over_a_form_s_drawing_copies_the_form() {
        let form = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 0 300 50]",
            b"0 0 100 20 re f",
        ))
        .unwrap();
        let bytes = page(b"q 1 0 0 1 72 690 cm /Fm0 Do Q", "/XObject << /Fm0 5 0 R >>", &[form]);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        mark_and_apply(&mut doc, vec![area(80.0, 695.0, 120.0, 705.0)]).unwrap();
        let bytes = content(&doc);
        assert!(!holds(&bytes, b"Fm0 Do") && holds(&bytes, b"re"));
    }

    /// A font that states no width for its glyphs: the selection warns `UnreadableText`.
    #[test]
    fn a_page_with_text_that_can_t_be_placed_is_refused() {
        let bytes = page(
            b"BT /F2 12 Tf 72 700 Td (SECRET-unplaced-1) Tj ET",
            "/Font << /F2 << /Type /Font /Subtype /Type1 /BaseFont /NotAStandardFont >> >>",
            &[],
        );
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        let err = mark_and_apply(&mut doc, vec![area(60.0, 690.0, 300.0, 715.0)]).unwrap_err();
        assert_eq!(reason(&err), "it shows text that can't be read or placed");
    }

    #[test]
    fn clipping_text_is_refused() {
        let bytes = page(b"BT /F1 12 Tf 7 Tr 72 700 Td (SECRET-clip-1) Tj ET", "", &[]);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        let err = mark_and_apply(&mut doc, vec![area(60.0, 690.0, 300.0, 715.0)]).unwrap_err();
        assert_eq!(err.code(), "redaction-incomplete");
    }
}

mod saving {
    use super::*;
    use laminapdf_save::{Restriction, RewriteReason};

    /// `ApplyRedactions` is class `Document` and needs a full rewrite, so every signed fixture
    /// judges it a `Conflict` (E12 plan §6): no certification, P1, P2, P3, a `FieldMDP` lock and
    /// usage rights.
    #[test]
    fn every_signed_fixture_judges_applying_a_conflict() {
        let op: Op = ApplyRedactions::new(vec!["a90.0".parse().unwrap()], Vec::new()).into();
        assert_eq!(op.class(), laminapdf_ops::ModificationClass::Document);
        assert!(op.requires_rewrite());
        for name in [
            "approval.pdf",
            "certified-p1.pdf",
            "certified-p2.pdf",
            "certified-p3.pdf",
            "locked.pdf",
            "usage-rights.pdf",
        ] {
            let doc = open(&fixture(&format!("signed/{name}")));
            let planner = SavePlanner::new(&doc).unwrap();
            let violations = planner.would_violate(&op);
            let signatures = planner.constraint().signatures.len();
            let signed_bytes = violations
                .iter()
                .filter(|v| v.restriction == Restriction::SignedBytes)
                .count();
            assert!(signatures > 0 && signed_bytes == signatures, "{name}");
            let mut constraint = planner.constraint().clone();
            constraint.violations.extend(violations);
            constraint.rewrite_reasons.push(RewriteReason::OpRequiresRewrite);
            assert_eq!(constraint.kind(), ConstraintKind::Conflict, "{name}");
        }
    }
}

/// The corpus tier (E12 plan §11): an area over the top half of each corpus file's first page
/// is applied or refused with a code, never a panic; when applied, every glyph it took is gone
/// from the page's text, whatever font drew it.
#[test]
fn every_corpus_file_is_redacted_or_refused() {
    let dir = fixtures_dir().join("corpus");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        })
        .collect();
    names.sort();
    let mut applied = 0;
    for name in names {
        let Ok(doc) = Document::open(
            std::fs::read(dir.join(&name)).unwrap(),
            laminapdf_cos::OpenOptions::default(),
        ) else {
            continue;
        };
        let mut doc = doc.with_appearances(AnnotationAppearances);
        let Some(page) = doc.pages().ok().and_then(|p| p.get(0).map(|p| p.id().clone())) else {
            continue;
        };
        let half = area(-1.0e4, 396.0, 1.0e4, 1.0e4);
        let taken: Vec<String> = laminapdf_ops::redaction_selection(&doc, &page, std::slice::from_ref(&half))
            .map(|s| s.stretches.into_iter().map(|s| s.text).collect())
            .unwrap_or_default();
        let Ok(marked) = doc.apply_all(Origin::Local, [MarkRedaction::new(page, half).into()]) else {
            continue;
        };
        match apply(&mut doc, &marked.created_annotations) {
            Ok(()) => {
                applied += 1;
                let left = page_text(&doc);
                for stretch in taken.iter().filter(|t| t.len() > 6) {
                    assert!(
                        !left.contains(stretch.as_str()),
                        "{name}: {stretch} is still on the page"
                    );
                }
            }
            Err(e) => assert!(
                matches!(e.code(), "redaction-incomplete" | "limit-exceeded"),
                "{name}: {e}"
            ),
        }
    }
    assert!(applied > 0, "no corpus file was redacted");
}

/// What review round 1 found: ways the removed width stayed recoverable or a layer stayed, each
/// a width pair that must give the same content, or a page that must be refused.
mod leaks {
    use super::*;

    /// Applies `marks(doc)` to `bytes` and returns the page's content, or the error's code.
    fn applied_with(bytes: &[u8], marks: &dyn Fn(&Document) -> Vec<RedactArea>) -> Result<Vec<u8>, &'static str> {
        let mut doc = open(bytes).with_appearances(AnnotationAppearances);
        let areas = marks(&doc);
        match mark_and_apply(&mut doc, areas) {
            Ok(_) => Ok(content(&doc)),
            Err(e) => Err(e.code()),
        }
    }

    /// A text mark over each of `words`.
    fn over(words: &[&'static str]) -> impl Fn(&Document) -> Vec<RedactArea> {
        move |doc| words.iter().map(|w| RedactArea::text(quads_of(doc, w))).collect()
    }

    fn same(build: fn(&str) -> Vec<u8>, extra: &[&'static str]) {
        let marks = |name: &'static str| {
            let mut words = vec![name];
            words.extend(extra);
            words
        };
        let a = applied_with(&build(SHORT), &over(&marks(SHORT))).unwrap();
        let b = applied_with(&build(LONG), &over(&marks(LONG))).unwrap();
        assert!(
            a == b,
            "the content differs\n{}\n---\n{}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
        for name in [SHORT, LONG] {
            let bytes = applied_with(&build(name), &over(&marks(name))).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains(name), "{name} is still in the content");
        }
    }

    /// One visual line drawn in two passes: the words round the name first, placed where the
    /// name ends, then the name itself.
    fn two_passes(name: &str) -> Vec<u8> {
        let x_name = 72.0 + width("The patient ");
        let x_after = x_name + width(name) + width(" ");
        page(
            format!(
                "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (The patient ) Tj ET BT /F1 12 Tf {x_after:.3} 700 Td (was admitted today.) Tj ET BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET BT /F1 12 Tf {x_name:.3} 700 Td ({name}) Tj ET"
            )
            .as_bytes(),
            "",
            &[],
        )
    }

    #[test]
    fn a_line_drawn_in_two_passes_moves_as_one() {
        same(two_passes, &[]);
    }

    /// Two words marked apart, the space between them under neither mark.
    fn two_words(first: &str) -> Vec<u8> {
        page(
            format!(
                "BT /F1 12 Tf 14 TL 72 714 Td (A line above the name, in its paragraph.) Tj T* (Name: {first} Smith born in Leeds.) Tj T* (A line below it, in the same paragraph.) Tj ET"
            )
            .as_bytes(),
            "",
            &[],
        )
    }

    #[test]
    fn the_space_between_two_marks_goes_with_them() {
        same(two_words, &["Smith"]);
    }

    /// A lone left-aligned line, with the margin set by a heading far above it.
    fn lone(name: &str) -> Vec<u8> {
        page(
            format!(
                "BT /F1 12 Tf 72 750 Td (Heading at the margin far above.) Tj ET BT /F1 12 Tf 72 700 Td (Name: {name} born in Leeds.) Tj ET"
            )
            .as_bytes(),
            "",
            &[],
        )
    }

    #[test]
    fn a_lone_line_keeps_its_start() {
        same(lone, &[]);
    }

    /// The indented first line of a ragged-right paragraph.
    fn indented(name: &str) -> Vec<u8> {
        page(
            format!(
                "BT /F1 12 Tf 14 TL 72 742 Td (Last line of the paragraph before.) Tj ET BT /F1 12 Tf 14 TL 90 714 Td (Dear {name}, thank you for your letter.) Tj T* -18 0 Td (We have looked into the matter you raised) Tj T* (and will write again soon.) Tj ET"
            )
            .as_bytes(),
            "",
            &[],
        )
    }

    #[test]
    fn an_indented_first_line_keeps_its_start() {
        same(indented, &[]);
    }

    /// An area mark drawn round the name with a margin of a point: its own width is the
    /// name's, so what is left of it must not be drawn.
    #[test]
    fn an_area_round_a_name_leaves_no_sliver_as_wide_as_it() {
        let around = |name: &'static str| {
            move |_: &Document| {
                let x0 = 72.0 + width("Name: ");
                let x1 = x0 + width(name);
                vec![area(x0 - 1.0, 698.0, x1 + 1.0, 709.0)]
            }
        };
        let a = applied_with(&two_words(SHORT), &around(SHORT)).unwrap();
        let b = applied_with(&two_words(LONG), &around(LONG)).unwrap();
        assert!(
            a == b,
            "{}\n---\n{}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
    }

    /// The rest of the line drawn by a form placed after the name: it can't move, so applying
    /// is refused.
    fn form_after(name: &str) -> Vec<u8> {
        let x_after = 72.0 + width("Name: ") + width(name) + 4.0;
        let form = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 -2 120 9] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>",
            b"BT /F1 12 Tf 0 0 Td (aged 42, of Leeds.) Tj ET",
        ))
        .unwrap();
        page(
            format!(
                "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (Name: {name}) Tj ET q 1 0 0 1 {x_after:.3} 700 cm /Fx Do Q BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET"
            )
            .as_bytes(),
            "/XObject << /Fx 5 0 R >>",
            &[form],
        )
    }

    #[test]
    fn a_form_after_the_gap_on_the_line_is_refused() {
        for name in [SHORT, LONG] {
            assert_eq!(
                applied_with(&form_after(name), &over(&[name])),
                Err("redaction-incomplete")
            );
        }
    }

    /// A drawing (a box) after the name on its line: its place holds the width too.
    #[test]
    fn a_drawing_after_the_gap_on_the_line_is_refused() {
        let build = |name: &str| {
            let x = 72.0 + width("Name: ") + width(name) + 4.0;
            page(
                format!("BT /F1 12 Tf 72 700 Td (Name: {name}) Tj ET {x:.3} 698 6 6 re f").as_bytes(),
                "",
                &[],
            )
        };
        assert_eq!(applied_with(&build(LONG), &over(&[LONG])), Err("redaction-incomplete"));
    }

    /// Replacement text in a named property list stays in the resources until the structure
    /// and property lists are scrubbed, so applying is refused.
    #[test]
    fn replacement_text_in_a_named_property_list_is_refused() {
        let bytes = page(
            b"BT /F1 12 Tf 14 TL 72 714 Td (A line above the name.) Tj T* (Name: ) Tj /Span /P1 BDC (Bartholomew) Tj EMC ( born in Leeds.) Tj ET",
            "/Properties << /P1 << /ActualText (Bartholomew) >> >>",
            &[],
        );
        assert_eq!(
            applied_with(&bytes, &over(&["Bartholomew"])),
            Err("redaction-incomplete")
        );
    }

    /// A Type 3 glyph whose procedure shows text: the procedure stays in the font until fonts
    /// are cut, so applying is refused.
    #[test]
    fn a_type3_glyph_whose_procedure_shows_text_is_refused() {
        let procedure =
            String::from_utf8(stream_body("", b"1000 0 d0 BT /F1 400 Tf 0 100 Td (SECRET-NAME) Tj ET")).unwrap();
        let bytes = page(
            b"BT /F1 12 Tf 72 700 Td (Name: ) Tj /T3 12 Tf (a) Tj /F1 12 Tf ( born in Leeds.) Tj ET",
            "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /T3 << /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 5 0 R >> /Encoding << /Type /Encoding /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >> >>",
            &[procedure],
        );
        let x = 72.0 + width("Name: ");
        let marks = move |_: &Document| vec![area(x + 2.0, 700.0, x + 8.0, 708.0)];
        assert_eq!(applied_with(&bytes, &marks), Err("redaction-incomplete"));
    }

    /// The same Type 3 font, as an object of its own, beside a mark over Helvetica text only:
    /// its procedures stay as they were, so they don't stop the Helvetica glyphs going, though
    /// those now have ink boxes of their own (the standard 14's AFM boxes).
    #[test]
    fn a_type3_font_the_marks_leave_alone_does_not_refuse_them() {
        let procedure =
            String::from_utf8(stream_body("", b"1000 0 d0 BT /F1 400 Tf 0 100 Td (SECRET-NAME) Tj ET")).unwrap();
        let bytes = page(
            b"BT /F1 12 Tf 72 700 Td (Name: ) Tj /T3 12 Tf (a) Tj /F1 12 Tf ( born in Leeds.) Tj ET",
            "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /T3 6 0 R >>",
            &[
                procedure,
                "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 5 0 R >> /Encoding << /Type /Encoding /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>".to_owned(),
            ],
        );
        let applied = applied_with(&bytes, &over(&["Leeds"])).unwrap();
        assert!(!holds(&applied, b"Leeds"));
    }

    /// A mark with a chain of 2,000 replies listed newest first: the replies go with it, in
    /// work that grows with their number.
    #[test]
    fn a_long_reply_chain_goes_with_its_mark() {
        let count = 2000;
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        ];
        let annots: Vec<String> = (5..6 + count).map(|n| format!("{n} 0 R")).collect();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Annots [{}] >>",
            annots.join(" ")
        ));
        objects.push(
            String::from_utf8(stream_body(
                "",
                b"BT /F1 12 Tf 72 700 Td (Name: Bartholomew born) Tj ET",
            ))
            .unwrap(),
        );
        objects.push("<< /Type /Annot /Subtype /Redact /Rect [100 695 190 712] /P 3 0 R >>".to_owned());
        for k in 0..count {
            let parent = if k + 1 == count { 5 } else { 7 + k };
            objects.push(format!(
                "<< /Type /Annot /Subtype /Text /Rect [0 0 10 10] /Contents (r{k}) /IRT {parent} 0 R >>"
            ));
        }
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let mut doc = open(&classic_with_root(&refs, ""));
        apply(&mut doc, &["a5.0".parse().unwrap()]).unwrap();
        let pages = doc.pages().unwrap();
        assert_eq!(doc.annotations(&pages.get(0).unwrap()).unwrap().len(), 0);
    }
}

/// What review round 2 found.
mod leaks2 {
    use super::*;

    const ABOVE: &str = "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET ";
    const BELOW: &str = "BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET ";

    /// Applies a text mark over `word` and returns the page's content, or the error's code.
    fn applied(bytes: &[u8], word: &str) -> Result<Vec<u8>, &'static str> {
        let mut doc = open(bytes).with_appearances(AnnotationAppearances);
        let quads = quads_of(&doc, word);
        match mark_and_apply(&mut doc, vec![RedactArea::text(quads)]) {
            Ok(_) => Ok(content(&doc)),
            Err(e) => Err(e.code()),
        }
    }

    fn same(build: impl Fn(&str) -> Vec<u8>) {
        let a = applied(&build(SHORT), SHORT).unwrap();
        let b = applied(&build(LONG), LONG).unwrap();
        assert!(
            a == b,
            "{}\n---\n{}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
    }

    fn refused(build: impl Fn(&str) -> Vec<u8>) {
        for name in [SHORT, LONG] {
            assert_eq!(
                applied(&build(name), name).map(|_| ()),
                Err("redaction-incomplete"),
                "{name}"
            );
        }
    }

    /// Oblique text (a skew, as producers fake italics) with narrow letters: the mark's quads
    /// must be read the right way round, or the selection takes nothing and the box covers the
    /// name it left.
    #[test]
    fn a_text_mark_over_narrow_oblique_letters_takes_them() {
        for (skew, name) in [(0.2, "Iliji"), (0.25, "Ilti"), (0.4, "Jo")] {
            let bytes = page(
                format!("BT /F1 12 Tf 1 0 {skew} 1 72 714 Tm (A line above the name here.) Tj 1 0 {skew} 1 72 700 Tm (Name: {name} born in Leeds.) Tj 1 0 {skew} 1 72 686 Tm (A line below the name here.) Tj ET").as_bytes(),
                "",
                &[],
            );
            let out = applied(&bytes, name).unwrap();
            assert!(!String::from_utf8_lossy(&out).contains(name), "{skew} {name}");
        }
    }

    /// A text mark whose quads are a bow tie whichever order they are read in covers glyphs it
    /// can't take: applying refuses rather than box text it left.
    #[test]
    fn a_text_mark_covering_text_it_did_not_take_is_refused() {
        let bytes = width_pair(LONG);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        let q = quads_of(&doc, LONG);
        let (first, last) = (q[0], q[q.len() - 1]);
        // Upper left, lower right, upper right, lower left: crossed both ways.
        let crossed = [first[0], last[3], last[1], first[2]];
        let err = mark_and_apply(&mut doc, vec![RedactArea::text(vec![crossed])]).unwrap_err();
        assert_eq!(err.code(), "redaction-incomplete");
    }

    /// An invisible name between visible words: its gap gets no box, and no box as wide as it.
    #[test]
    fn an_invisible_name_leaves_no_box_as_wide_as_it() {
        same(|n| {
            page(
                format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: ) Tj 3 Tr ({n}) Tj 0 Tr ( was born.) Tj ET {BELOW}")
                    .as_bytes(),
                "",
                &[],
            )
        });
    }

    /// A footnote mark raised after the name, and subscripts lowered by `Ts` or placed by `Td`:
    /// they sit off the line's baseline, can't move with it, and were placed where the name
    /// ended. One raised less than 0.4 em is on the line and moves with it.
    #[test]
    fn a_raised_or_lowered_glyph_after_the_gap_is_refused() {
        let raised = |rise: f64| {
            move |n: &str| {
                page(format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n}) Tj /F1 7 Tf {rise} Ts (1) Tj 0 Ts /F1 12 Tf ( was born in Leeds.) Tj ET {BELOW}").as_bytes(), "", &[])
            }
        };
        same(raised(3.0));
        refused(raised(6.0));
        refused(|n| {
            page(format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n}) Tj /F1 8 Tf -5.4 Ts (2) Tj 0 Ts /F1 12 Tf ( was born.) Tj ET {BELOW}").as_bytes(), "", &[])
        });
        refused(|n| {
            let x = 72.0 + width(&format!("Name: {n}"));
            page(
                format!(
                    "{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n}) Tj ET BT /F1 8 Tf {x:.3} 694.5 Td (2) Tj ET {BELOW}"
                )
                .as_bytes(),
                "",
                &[],
            )
        });
    }

    /// A drop cap on the third line's baseline, and a large heading close above the name's
    /// line: neither joins the name's line.
    #[test]
    fn a_large_glyph_near_the_line_does_not_join_it() {
        same(|n| {
            page(format!("BT /F1 12 Tf 14 TL 100 700 Td (he patient was seen on the ward today.) Tj T* (Name: {n} born in Leeds, seen twice.) Tj T* (Discharged home with advice to rest.) Tj ET BT /F1 40 Tf 72 672 Td (T) Tj ET").as_bytes(), "", &[])
        });
        same(|n| {
            page(format!("BT /F1 30 Tf 72 711 Td (Patient Record Heading) Tj ET BT /F1 12 Tf 72 700 Td (Name: {n} was born in Leeds today.) Tj ET {BELOW}").as_bytes(), "", &[])
        });
    }

    /// A link annotation on the words after the name: its rectangle was placed where they were.
    #[test]
    fn a_link_after_the_gap_is_refused() {
        refused(|n| {
            let x = 72.0 + width(&format!("Name: {n} at "));
            let w = width("bart@example.com");
            let content = String::from_utf8(stream_body(
                "",
                format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n} at bart@example.com today.) Tj ET {BELOW}")
                    .as_bytes(),
            ))
            .unwrap();
            let objects = [
                "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [5 0 R] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> >>".to_owned(),
                content,
                format!("<< /Type /Annot /Subtype /Link /Rect [{x:.3} 697 {:.3} 709] /Border [0 0 0] /A << /S /URI /URI (mailto:x@example.com) >> >>", x + w),
            ];
            let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
            classic_with_root(&refs, "")
        });
    }

    /// An underline under the words after the name, just below their descenders.
    #[test]
    fn an_underline_just_below_the_line_after_the_gap_is_refused() {
        for dy in [2.0, 3.0, 4.0] {
            refused(|n| {
                let x = 72.0 + width(&format!("Name: {n} "));
                let w = width("was born");
                page(format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n} was born in Leeds.) Tj ET {x:.3} {:.3} {w:.3} 0.6 re f {BELOW}", 700.0 - dy).as_bytes(), "", &[])
            });
        }
    }

    /// A glyph drawn over the words after the name, 2 points above their baseline: on the same
    /// line, but stacked on it, so it can't be written as one line.
    #[test]
    fn stacked_text_on_the_line_is_refused() {
        refused(|n| {
            let x = 72.0 + width(&format!("Name: {n} w"));
            page(format!("{ABOVE}BT /F1 12 Tf 72 700 Td (Name: {n} was born in Leeds.) Tj ET BT /F1 12 Tf {x:.3} 702 Td (x) Tj ET {BELOW}").as_bytes(), "", &[])
        });
    }

    /// Text placed from the pen more than 2 em after the name (a `TJ` jump): a column of its
    /// own, but where it starts still holds the name's width.
    #[test]
    fn text_placed_from_the_pen_far_after_the_gap_is_refused() {
        refused(|n| {
            page(
                format!("{ABOVE}BT /F1 12 Tf 72 700 Td [(Name: {n}) -3000 (Ref 12)] TJ ET {BELOW}").as_bytes(),
                "",
                &[],
            )
        });
    }
}

/// What review round 3 found.
mod leaks3 {
    use super::*;

    const ABOVE: &str = "(A line above the name, in its paragraph.)";
    const BELOW: &str = "(A line below it, in the same paragraph.)";

    fn applied(bytes: &[u8], areas: &dyn Fn(&Document) -> Vec<RedactArea>) -> Result<Vec<u8>, &'static str> {
        let mut doc = open(bytes).with_appearances(AnnotationAppearances);
        let marks = areas(&doc);
        match mark_and_apply(&mut doc, marks) {
            Ok(_) => Ok(content(&doc)),
            Err(e) => Err(e.code()),
        }
    }

    fn refused(build: impl Fn(&str) -> String) {
        for name in [SHORT, LONG] {
            let bytes = page(build(name).as_bytes(), "", &[]);
            let over = |doc: &Document| vec![RedactArea::text(quads_of(doc, name))];
            assert_eq!(
                applied(&bytes, &over).map(|_| ()),
                Err("redaction-incomplete"),
                "{name}"
            );
        }
    }

    /// Text the pen placed after a removed name, however far on and whatever comes between:
    /// a bullet in a text object of its own, a column placed by `Tm`, a `TJ` number that moves
    /// the pen back, a rise that puts it on another line.
    #[test]
    fn text_the_pen_placed_after_a_removed_name_is_refused() {
        refused(|n| {
            let col = 72.0 + width(&format!("Name: {n}")) + 180.0 - width("*") - 1.0;
            format!(
                "BT /F1 12 Tf 14 TL 72 700 Td {ABOVE} Tj T* [(Name: {n}) -15000 (third col)] TJ T* {BELOW} Tj ET BT /F1 12 Tf 1 0 0 1 {col:.4} 686 Tm (*) Tj ET"
            )
        });
        refused(|n| {
            format!(
                "BT /F1 12 Tf 14 TL 72 700 Td {ABOVE} Tj T* [(Name: {n}) -15000 (third col)] TJ T* {BELOW} Tj ET BT /F1 12 Tf 1 0 0 1 220 686 Tm (col2) Tj ET"
            )
        });
        refused(|n| {
            format!(
                "BT /F1 12 Tf 14 TL 300 700 Td (A line above the name in its paragraph) Tj T* [(Name: {n}) 16667 (X)] TJ T* (A line below it in the same paragraph) Tj ET"
            )
        });
        refused(|n| {
            format!("BT /F1 12 Tf 14 TL 72 700 Td {ABOVE} Tj T* (Name: {n}) Tj 12 Ts (note) Tj 0 Ts T* {BELOW} Tj ET")
        });
    }

    /// Text drawn twice on one line (a fake bold 0.3 points over, an invisible copy over the
    /// born-digital text): laid end to end it would be garbled, so applying refuses.
    #[test]
    fn text_drawn_twice_on_one_line_is_refused() {
        refused(|n| {
            let (x, x2) = (72.0 + width("Name: "), 72.3 + width("Name: "));
            format!(
                "BT /F1 12 Tf 14 TL 72 700 Td {ABOVE} Tj T* (Name: ) Tj ET BT /F1 12 Tf {x:.4} 686 Td ({n}) Tj ( born in Leeds.) Tj ET BT /F1 12 Tf {x2:.4} 686 Td ({n}) Tj ( born in Leeds.) Tj ET BT /F1 12 Tf 72 672 Td {BELOW} Tj ET"
            )
        });
        refused(|n| {
            format!(
                "BT /F1 12 Tf 14 TL 72 700 Td {ABOVE} Tj T* (Name: ) Tj ({n}) Tj ( born in Leeds, seen twice.) Tj T* {BELOW} Tj ET BT 3 Tr /F1 12 Tf 72 686 Td (Name: {n} born in Leeds, seen twice.) Tj ET"
            )
        });
    }

    /// A text mark with a flat quad (no area) beside real ones: the flat one takes nothing and
    /// the rest apply.
    #[test]
    fn a_flat_quad_in_a_text_mark_takes_nothing_and_refuses_nothing() {
        let bytes = width_pair(LONG);
        let with_flat = |doc: &Document| {
            let mut quads = quads_of(doc, LONG);
            let [_, _, ll, lr] = quads[0];
            quads.push([ll, lr, ll, lr]);
            vec![RedactArea::text(quads)]
        };
        let out = applied(&bytes, &with_flat).unwrap();
        assert!(!String::from_utf8_lossy(&out).contains(LONG));
    }
}
