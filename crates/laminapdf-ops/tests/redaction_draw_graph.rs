//! `ApplyRedactions` along the draw path (E12 plan §3.3), behind `--cfg laminapdf_unstable_redaction`
//! until redaction is complete: a mark that reaches into a Form `XObject` edits a copy of it made
//! for that one use, a page that shares its resources or content with another edits its own, and
//! once the marks are applied no pre-apply version of an edited object is reachable from the
//! trailer, unless a page draws it where no mark reaches. The draw-graph fixtures of
//! `fixtures/redaction/` are written here (`UPDATE_GOLDEN=1` rewrites them).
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

use std::collections::BTreeSet;

use common::{classic_with_root, fixture, fixtures_dir, open, snapshot, stream_body};
use laminapdf_build::AnnotationAppearances;
use laminapdf_content::{ContentOps, ContentOwner};
use laminapdf_cos::Object;
use laminapdf_model::{AnnotId, UserSpacePoint};
use laminapdf_ops::{ApplyRedactions, Document, MarkRedaction, Op, Origin, RedactArea};
use laminapdf_text::TextExtractor;

/// Helvetica, not embedded, as `/F1`.
const HELVETICA: &str =
    "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >>";

/// A page of US Letter under `/Pages` (object 2) drawing content object `contents` with
/// `resources` (a dictionary or a reference).
fn page_object(contents: u32, resources: &str) -> String {
    format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {contents} 0 R /Resources {resources} >>")
}

/// A content stream object.
fn content_object(content: &str) -> String {
    String::from_utf8(stream_body("", content.as_bytes())).unwrap()
}

/// A Form `XObject` with Helvetica as `/F1` and `extra` resources.
fn form_object(bbox: &str, extra: &str, content: &str) -> String {
    String::from_utf8(stream_body(
        &format!("/Type /XObject /Subtype /Form /BBox [{bbox}] /Resources << {HELVETICA} {extra} >>"),
        content.as_bytes(),
    ))
    .unwrap()
}

/// A file of `objects` from object 1 (the catalog) on.
fn file(objects: &[String]) -> Vec<u8> {
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    classic_with_root(&refs, "")
}

/// `form-shared.pdf`: a form (object 7) drawn twice on page 1 and once on page 2, naming
/// `SECRET-form-1`.
fn form_shared() -> Vec<u8> {
    let resources = format!("<< {HELVETICA} /XObject << /Fm1 7 0 R >> >>");
    file(&[
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page_object(5, &resources),
        page_object(6, &resources),
        content_object(
            "BT /F1 12 Tf 72 740 Td (Page one heading) Tj ET q 1 0 0 1 72 690 cm /Fm1 Do Q q 1 0 0 1 72 490 cm /Fm1 Do Q",
        ),
        content_object("BT /F1 12 Tf 72 740 Td (Page two heading) Tj ET q 1 0 0 1 72 690 cm /Fm1 Do Q"),
        form_object(
            "0 0 468 40",
            "",
            "BT /F1 12 Tf 0 20 Td (Patient: SECRET-form-1 seen today.) Tj ET",
        ),
    ])
}

/// `form-nested.pdf`: page → form A (object 5) → form B (object 6), which names
/// `SECRET-nested-1`.
fn form_nested() -> Vec<u8> {
    file(&[
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        page_object(4, "<< /XObject << /FmA 5 0 R >> >>"),
        content_object("q 1 0 0 1 72 600 cm /FmA Do Q"),
        form_object(
            "0 0 468 200",
            "/XObject << /FmB 6 0 R >>",
            "BT /F1 12 Tf 0 150 Td (Outer form line.) Tj ET q 1 0 0 1 0 50 cm /FmB Do Q",
        ),
        form_object(
            "0 0 468 40",
            "",
            "BT /F1 12 Tf 0 20 Td (Inner: SECRET-nested-1 here.) Tj ET",
        ),
    ])
}

/// `resources-shared.pdf`: two pages share one resource dictionary (object 7), which names a
/// form (object 8) only page 2 draws.
fn resources_shared() -> Vec<u8> {
    file(&[
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page_object(5, "7 0 R"),
        page_object(6, "7 0 R"),
        content_object("BT /F1 12 Tf 72 700 Td (Name: SECRET-res-1 here.) Tj ET"),
        content_object(
            "BT /F1 12 Tf 72 700 Td (Page two keeps SECRET-res-2 here.) Tj ET q 1 0 0 1 72 600 cm /Fm1 Do Q",
        ),
        format!("<< {HELVETICA} /XObject << /Fm1 8 0 R >> >>"),
        form_object("0 0 300 30", "", "BT /F1 12 Tf 0 10 Td (Shared form text.) Tj ET"),
    ])
}

/// `contents-shared.pdf`: two pages draw one content stream (object 5).
fn contents_shared() -> Vec<u8> {
    let resources = format!("<< {HELVETICA} >>");
    file(&[
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page_object(5, &resources),
        page_object(5, &resources),
        content_object("BT /F1 12 Tf 72 700 Td (Name: SECRET-contents-1 here.) Tj ET"),
    ])
}

type Fixture = (&'static str, fn() -> Vec<u8>, &'static [(&'static str, u32)]);

const FIXTURES: [Fixture; 4] = [
    (
        "form-shared",
        form_shared,
        &[("SECRET-form-1", 0), ("SECRET-form-1", 1)],
    ),
    ("form-nested", form_nested, &[("SECRET-nested-1", 0)]),
    (
        "resources-shared",
        resources_shared,
        &[("SECRET-res-1", 0), ("SECRET-res-2", 1)],
    ),
    (
        "contents-shared",
        contents_shared,
        &[("SECRET-contents-1", 0), ("SECRET-contents-1", 1)],
    ),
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
            .iter()
            .map(|(m, page)| serde_json::json!({ "text": m, "page": page, "layer": "page-text" }))
            .collect();
        let expected = format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::json!({ "markers": markers })).unwrap()
        );
        if updating() {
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

/// Page `index`'s glyphs, read again.
fn glyphs(doc: &Document, index: usize) -> Vec<laminapdf_text::Glyph> {
    let pages = doc.pages().unwrap();
    TextExtractor::new()
        .page(doc, &pages.get(index).unwrap())
        .unwrap()
        .glyphs
}

/// Page `index`'s text, glyph by glyph.
fn page_text(doc: &Document, index: usize) -> String {
    glyphs(doc, index).iter().map(|g| g.text.as_str()).collect()
}

/// Page `index`'s glyphs as text and origin: what extracting it gives.
fn extracted(doc: &Document, index: usize) -> Vec<(String, [f64; 2])> {
    glyphs(doc, index)
        .iter()
        .map(|g| (g.text.clone(), [g.origin.x, g.origin.y]))
        .collect()
}

/// The quads of the `nth` run of glyphs on page `index` that spells `word`, in `/QuadPoints`
/// order.
fn quads_of(doc: &Document, index: usize, word: &str, nth: usize) -> Vec<[UserSpacePoint; 4]> {
    let pages = doc.pages().unwrap();
    let text = TextExtractor::new().page(doc, &pages.get(index).unwrap()).unwrap();
    let joined: String = text.glyphs.iter().map(|g| g.text.as_str()).collect();
    let start = joined
        .match_indices(word)
        .nth(nth)
        .unwrap_or_else(|| panic!("{word} not on page {index}"))
        .0;
    let first = joined[..start].chars().count();
    text.glyphs[first..first + word.chars().count()]
        .iter()
        .map(|g| {
            let [a, b, c, d] = g.quad.map(|p| text.frame.to_user_space(p));
            [d, c, a, b]
        })
        .collect()
}

/// Marks `areas` on page `index`.
fn mark(doc: &mut Document, index: usize, areas: Vec<RedactArea>) -> Vec<AnnotId> {
    let page = doc.pages().unwrap().get(index).unwrap().id().clone();
    let ops: Vec<Op> = areas
        .into_iter()
        .map(|a| MarkRedaction::new(page.clone(), a).into())
        .collect();
    doc.apply_all(Origin::Local, ops).unwrap().created_annotations
}

fn apply(doc: &mut Document, marks: &[AnnotId]) -> laminapdf_ops::Result<()> {
    doc.apply_all(Origin::Local, [ApplyRedactions::new(marks.to_vec(), Vec::new()).into()])
        .map(|_| ())
}

/// Text marks over the `nth` run of each word on page `index`, then applied.
fn redact(doc: &mut Document, index: usize, words: &[(&str, usize)]) -> laminapdf_ops::Result<()> {
    let areas = words
        .iter()
        .map(|(w, nth)| RedactArea::text(quads_of(doc, index, w, *nth)))
        .collect();
    let marks = mark(doc, index, areas);
    apply(doc, &marks)
}

/// Page `index`'s content streams, decoded and joined.
fn content(doc: &Document, index: usize) -> Vec<u8> {
    let pages = doc.pages().unwrap();
    let page = pages.get(index).unwrap();
    ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone()))
        .unwrap()
        .source()
        .to_vec()
}

/// Every object reachable from the trailer, by number (`/ID` aside).
fn reachable(doc: &Document) -> BTreeSet<u32> {
    let mut seen = BTreeSet::new();
    let mut stack: Vec<Object> = doc
        .trailer()
        .iter()
        .filter(|(k, _)| k.as_bytes() != b"ID")
        .map(|(_, v)| v.clone())
        .collect();
    while let Some(value) = stack.pop() {
        match value {
            Object::Ref(r) => {
                if seen.insert(r.num)
                    && let Ok(object) = doc.object(r.num)
                {
                    stack.push((*object).clone());
                }
            }
            Object::Array(items) => stack.extend(items),
            Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| v.clone())),
            Object::Stream(s) => stack.extend(s.dict.iter().map(|(_, v)| v.clone())),
            _ => {}
        }
    }
    seen
}

/// Whether any stream the trailer reaches holds `text`, decoded, in a string's literal or
/// hexadecimal form.
fn reachable_streams_hold(doc: &Document, text: &str) -> bool {
    let hex: String = text.bytes().map(|b| format!("{b:02X}")).collect();
    let holds = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
    reachable(doc).into_iter().any(|num| {
        let Ok(object) = doc.object(num) else { return false };
        let Object::Stream(stream) = &*object else { return false };
        let Ok(bytes) = doc.cos().decode_stream(stream) else {
            return false;
        };
        holds(&bytes, text.as_bytes()) || holds(&bytes, hex.as_bytes()) || holds(&bytes, hex.to_lowercase().as_bytes())
    })
}

/// Page `index`'s own content and the value of every object its resources name, as they stand:
/// what draws it.
fn drawing_of(doc: &Document, index: usize) -> (Vec<u8>, Vec<(String, Object)>) {
    let pages = doc.pages().unwrap();
    let page = pages.get(index).unwrap();
    let mut named = Vec::new();
    if let Some(resources) = page.resources() {
        for (category, value) in resources.iter() {
            let Ok(sub) = doc.cos().deref(value) else { continue };
            let Some(sub) = sub.as_dict() else { continue };
            for (name, entry) in sub.iter() {
                let resolved = doc.cos().deref(entry).map_or(Object::Null, |o| (*o).clone());
                named.push((format!("{category:?}/{name:?}"), resolved));
            }
        }
    }
    (content(doc, index), named)
}

mod sharing {
    use super::*;

    /// A form drawn twice on page 1 and once on page 2: a mark over its first drawing on page
    /// 1 removes the name there alone; its second drawing and page 2 keep it, so the original
    /// stays, drawn where no mark reaches.
    #[test]
    fn a_form_drawn_twice_is_copied_for_the_drawing_a_mark_reaches() {
        let mut doc = doc("form-shared");
        let page_two = (extracted(&doc, 1), drawing_of(&doc, 1));
        let before = page_text(&doc, 0);
        assert_eq!(before.matches("SECRET-form-1").count(), 2);
        redact(&mut doc, 0, &[("SECRET-form-1", 0)]).unwrap();
        let after = page_text(&doc, 0);
        assert_eq!(after.matches("SECRET-form-1").count(), 1, "{after}");
        assert!(after.contains("Patient:") && after.contains("seen today."), "{after}");
        assert_eq!((extracted(&doc, 1), drawing_of(&doc, 1)), page_two);
        // The second drawing still draws the original.
        assert!(reachable(&doc).contains(&7));
    }

    /// Both drawings on page 1 marked: page 1 no longer names the form, page 2 keeps it (the
    /// original stays for the unmarked page only).
    #[test]
    fn a_form_drawn_under_marks_and_on_an_unmarked_page_keeps_the_original_for_that_page_only() {
        let mut doc = doc("form-shared");
        let page_two = (extracted(&doc, 1), drawing_of(&doc, 1));
        redact(&mut doc, 0, &[("SECRET-form-1", 0), ("SECRET-form-1", 1)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-form-1"));
        assert!(!String::from_utf8_lossy(&content(&doc, 0)).contains("SECRET-form-1"));
        assert_eq!((extracted(&doc, 1), drawing_of(&doc, 1)), page_two);
        let (_, named) = drawing_of(&doc, 0);
        assert!(
            named.iter().all(|(_, value)| !matches!(value, Object::Stream(s) if s.dict.get_name("Subtype") == Some(b"Form".as_slice()))),
            "page 1 still names a form: {named:?}"
        );
        assert!(reachable(&doc).contains(&7));
    }

    /// Page → form → form: both are copied, the name goes, and neither original stays.
    #[test]
    fn nested_forms_are_copied_and_no_original_is_reachable() {
        let mut doc = doc("form-nested");
        redact(&mut doc, 0, &[("SECRET-nested-1", 0)]).unwrap();
        let text = page_text(&doc, 0);
        assert!(!text.contains("SECRET-nested-1"), "{text}");
        assert!(text.contains("Outer form line.") && text.contains("Inner:"), "{text}");
        let reach = reachable(&doc);
        assert!(!reach.contains(&5) && !reach.contains(&6), "{reach:?}");
        assert!(!reachable_streams_hold(&doc, "SECRET-nested-1"));
    }

    /// Two pages share a resource dictionary: page 1 is redacted, the shared dictionary and
    /// page 2 stay as they were.
    #[test]
    fn a_shared_resource_dictionary_stays_for_the_other_page() {
        let mut doc = doc("resources-shared");
        let shared = (*doc.object(7).unwrap()).clone();
        let page_two = (extracted(&doc, 1), drawing_of(&doc, 1));
        redact(&mut doc, 0, &[("SECRET-res-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-res-1"));
        assert_eq!(*doc.object(7).unwrap(), shared);
        assert_eq!((extracted(&doc, 1), drawing_of(&doc, 1)), page_two);
        assert!(reachable_streams_hold(&doc, "SECRET-res-2"));
    }

    /// Two pages draw one content stream: page 1 is redacted, page 2 keeps the stream.
    #[test]
    fn a_shared_content_stream_stays_for_the_other_page() {
        let mut doc = doc("contents-shared");
        let shared = (*doc.object(5).unwrap()).clone();
        let page_two = (extracted(&doc, 1), drawing_of(&doc, 1));
        redact(&mut doc, 0, &[("SECRET-contents-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-contents-1"));
        assert!(!String::from_utf8_lossy(&content(&doc, 0)).contains("SECRET-contents-1"));
        assert_eq!(*doc.object(5).unwrap(), shared);
        assert_eq!((extracted(&doc, 1), drawing_of(&doc, 1)), page_two);
    }

    /// A page's own content stream named somewhere else too (here a private dictionary of the
    /// catalog's): once replaced, it leaves every dictionary that names it.
    #[test]
    fn a_replaced_original_leaves_every_dictionary_that_names_it() {
        let bytes = file(&[
            "<< /Type /Catalog /Pages 2 0 R /PieceInfo << /Other << /Private 4 0 R /Form 5 0 R >> >> >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} /XObject << /Fm1 5 0 R >> >>")),
            content_object("BT /F1 12 Tf 72 700 Td (Name: SECRET-named-1 here.) Tj ET q 1 0 0 1 72 600 cm /Fm1 Do Q"),
            form_object(
                "0 0 300 30",
                "",
                "BT /F1 12 Tf 0 10 Td (Form: SECRET-named-2 here.) Tj ET",
            ),
        ]);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        redact(&mut doc, 0, &[("SECRET-named-1", 0), ("SECRET-named-2", 0)]).unwrap();
        let reach = reachable(&doc);
        assert!(!reach.contains(&4) && !reach.contains(&5), "{reach:?}");
        assert!(!reachable_streams_hold(&doc, "SECRET-named-1"));
        assert!(!reachable_streams_hold(&doc, "SECRET-named-2"));
    }
}

mod undo {
    use super::*;
    use laminapdf_save::{Save, SaveMode, SaveOptions};

    fn saved(doc: &mut Document) -> Vec<u8> {
        let mut bytes = Vec::new();
        doc.save(&mut bytes, &SaveOptions::new().with_mode(SaveMode::FullRewrite))
            .unwrap();
        bytes
    }

    /// Undo restores the snapshot and the next save writes the bytes a document that never
    /// applied writes; redo gives the same redaction (ADR 0006 §3).
    #[test]
    fn undo_restores_the_snapshot_and_the_next_save_is_byte_identical() {
        let marked = || {
            let mut doc = doc("form-nested");
            let areas = vec![RedactArea::text(quads_of(&doc, 0, "SECRET-nested-1", 0))];
            let marks = mark(&mut doc, 0, areas);
            (doc, marks)
        };
        // Saved without applying, by a document that never applied.
        let bytes = saved(&mut marked().0);
        let (mut doc, marks) = marked();
        let before = snapshot(&doc);
        apply(&mut doc, &marks).unwrap();
        let after = snapshot(&doc);
        doc.undo().unwrap();
        assert_eq!(snapshot(&doc), before);
        doc.redo().unwrap();
        assert_eq!(snapshot(&doc), after);
        // A save needs rebasing before the next edit, so it comes last.
        doc.undo().unwrap();
        assert_eq!(saved(&mut doc), bytes);
    }
}

/// Width pairs inside forms (E12c's lesson, plan §3.2): two files that differ only in the
/// name's width must give the same content once the name goes, whether it is drawn by the page
/// or by a form.
mod widths {
    use super::*;

    const SHORT: &str = "Jo";
    const LONG: &str = "Bartholomew";

    /// The width of `text` in Helvetica at 12 points.
    fn width(text: &str) -> f64 {
        let bytes = file(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} >>")),
            content_object(&format!("BT /F1 12 Tf 0 0 Td ({text}) Tj ET")),
        ]);
        let doc = open(&bytes);
        glyphs(&doc, 0).iter().map(|g| g.advance.0).sum()
    }

    /// The paragraph of E12c's width pairs, in a form placed at (72, 600) whose `/BBox` is
    /// `bbox`.
    fn in_form(name: &str, bbox: &str) -> Vec<u8> {
        file(&[
            "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, "<< /XObject << /Fm1 5 0 R >> >>"),
            content_object("q 1 0 0 1 72 600 cm /Fm1 Do Q"),
            form_object(
                bbox,
                "",
                &format!(
                    "BT /F1 12 Tf 14 TL 0 100 Td (The patient was seen on the ward today.) Tj T* (Name: ) Tj ({name}) Tj ( born in Leeds, seen twice.) Tj T* (Discharged home with advice to rest.) Tj ET"
                ),
            ),
        ])
    }

    /// The paragraph in a form in a form.
    fn nested(name: &str) -> Vec<u8> {
        file(&[
            "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, "<< /XObject << /FmA 5 0 R >> >>"),
            content_object("q 1 0 0 1 72 500 cm /FmA Do Q"),
            form_object(
                "0 0 468 300",
                "/XObject << /FmB 6 0 R >>",
                "q 1 0 0 1 0 100 cm /FmB Do Q",
            ),
            form_object(
                "0 0 468 150",
                "",
                &format!(
                    "BT /F1 12 Tf 14 TL 0 100 Td (The patient was seen on the ward today.) Tj T* (Name: ) Tj ({name}) Tj ( born in Leeds, seen twice.) Tj T* (Discharged home with advice to rest.) Tj ET"
                ),
            ),
        ])
    }

    /// The page's content once a text mark over `name` is applied, or the error's code.
    fn applied(bytes: &[u8], name: &str) -> Result<Vec<u8>, &'static str> {
        let mut doc = open(bytes).with_appearances(AnnotationAppearances);
        match redact(&mut doc, 0, &[(name, 0)]) {
            Ok(()) => {
                let text = page_text(&doc, 0);
                assert!(!text.contains(name), "{text}");
                assert!(text.contains("born in Leeds"), "{text}");
                Ok(content(&doc, 0))
            }
            Err(e) => Err(e.code()),
        }
    }

    fn same(a: &[u8], b: &[u8]) {
        let (a, b) = (applied(a, SHORT).unwrap(), applied(b, LONG).unwrap());
        assert!(
            a == b,
            "the content differs\n{}\n---\n{}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
    }

    #[test]
    fn a_name_in_a_form_gives_the_same_content_whatever_its_width() {
        same(&in_form(SHORT, "0 0 468 150"), &in_form(LONG, "0 0 468 150"));
    }

    #[test]
    fn a_name_in_a_nested_form_gives_the_same_content_whatever_its_width() {
        same(&nested(SHORT), &nested(LONG));
    }

    /// A form whose box was set by the line it draws: its edge holds the name's width, so it
    /// must not reach the output.
    #[test]
    fn a_form_box_set_by_its_text_leaves_no_trace_of_the_width() {
        let tight = |name: &str| {
            let w = width(&format!("Name: {name} born in Leeds, seen twice."))
                .max(width("The patient was seen on the ward today."));
            format!("-2 60 {:.3} 112", w + 2.0)
        };
        same(&in_form(SHORT, &tight(SHORT)), &in_form(LONG, &tight(LONG)));
    }

    /// The rest of the line placed by a transformation (`cm`) where the name ended: the
    /// transformation holds the width, so applying is refused, in a form or on the page.
    #[test]
    fn text_placed_by_a_transformation_after_the_name_is_refused() {
        let on_page = |name: &str| {
            let after = 72.0 + width(&format!("Name: {name}"));
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, &format!("<< {HELVETICA} >>")),
                content_object(&format!(
                    "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (Name: {name}) Tj ET q 1 0 0 1 {after:.3} 700 cm BT /F1 12 Tf 0 0 Td ( born in Leeds.) Tj ET Q BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET"
                )),
            ])
        };
        let in_a_form = |name: &str| {
            let after = 72.0 + width(&format!("Name: {name}"));
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, &format!("<< {HELVETICA} /XObject << /Fx 5 0 R >> >>")),
                content_object(&format!(
                    "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (Name: {name}) Tj ET q 1 0 0 1 {after:.3} 700 cm /Fx Do Q BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET"
                )),
                form_object("0 -4 200 12", "", "BT /F1 12 Tf 0 0 Td ( born in Leeds.) Tj ET"),
            ])
        };
        for name in [SHORT, LONG] {
            assert_eq!(applied(&on_page(name), name), Err("redaction-incomplete"), "{name}");
            assert_eq!(applied(&in_a_form(name), name), Err("redaction-incomplete"), "{name}");
        }
    }

    /// A right-aligned block whose lines are each placed by a transformation of their own, set
    /// from each line's width so that it ends at x = 540: the line keeps its end, and its
    /// transformation, which nothing else shares, holds the width, on the page or as a form's
    /// placement.
    #[test]
    fn a_line_in_a_transformation_of_its_own_laid_out_from_its_end_is_refused() {
        let lines = |name: &str| {
            [
                format!("Prepared for {name} by the clinic"),
                "Second line of the block".to_owned(),
            ]
        };
        let on_page = |name: &str| {
            let mut content = String::from("BT /F1 12 Tf 72 760 Td (A heading at the margin.) Tj ET ");
            for (k, line) in lines(name).iter().enumerate() {
                let x = 540.0 - width(line);
                let y = 700 - 14 * k;
                content.push_str(&format!(
                    "q 1 0 0 1 {x:.3} {y} cm BT /F1 12 Tf 0 0 Td ({line}) Tj ET Q "
                ));
            }
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, &format!("<< {HELVETICA} >>")),
                content_object(&content),
            ])
        };
        let in_a_form = |name: &str| {
            let [first, second] = lines(name);
            let x = 540.0 - width(&first);
            let x2 = 540.0 - width(&second);
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, &format!("<< {HELVETICA} /XObject << /Fx 5 0 R >> >>")),
                content_object(&format!(
                    "BT /F1 12 Tf 72 760 Td (A heading at the margin.) Tj ET q 1 0 0 1 {x:.3} 700 cm /Fx Do Q BT /F1 12 Tf {x2:.3} 686 Td ({second}) Tj ET"
                )),
                form_object("0 -4 480 12", "", &format!("BT /F1 12 Tf 0 0 Td ({first}) Tj ET")),
            ])
        };
        for name in [SHORT, LONG] {
            assert_eq!(applied(&on_page(name), name), Err("redaction-incomplete"), "{name}");
            assert_eq!(applied(&in_a_form(name), name), Err("redaction-incomplete"), "{name}");
        }
    }

    /// The rest of the line drawn by a form placed with the page's own transformation, its
    /// text placed where the name (drawn by the page) ended: the mark doesn't reach the form,
    /// but its text is on the name's line, so it is copied into the page and moves with it.
    #[test]
    fn text_a_form_draws_on_the_line_moves_with_it() {
        let build = |name: &str| {
            let after = 72.0 + width(&format!("Name: {name}"));
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, &format!("<< {HELVETICA} /XObject << /Fx 5 0 R >> >>")),
                content_object(&format!(
                    "BT /F1 12 Tf 72 714 Td (A line above the name, in its paragraph.) Tj ET BT /F1 12 Tf 72 700 Td (Name: {name}) Tj ET /Fx Do BT /F1 12 Tf 72 686 Td (A line below it, in the same paragraph.) Tj ET"
                )),
                form_object(
                    "0 0 612 792",
                    "",
                    &format!("BT /F1 12 Tf {after:.3} 700 Td ( born in Leeds.) Tj ET"),
                ),
            ])
        };
        same(&build(SHORT), &build(LONG));
    }

    /// A form whose box clips what it draws keeps its box as a clip; with the box's edge just
    /// after the line (set by its text), the edge would hold the width, so applying is refused.
    #[test]
    fn a_clipping_box_set_by_the_text_is_refused() {
        let build = |name: &str| {
            // The box ends just after the name's line, whichever line is longest.
            let w = width(&format!("Name: {name} born in Leeds, seen twice."));
            file(&[
                "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
                page_object(4, "<< /XObject << /Fm1 5 0 R >> >>"),
                content_object("q 1 0 0 1 72 600 cm /Fm1 Do Q"),
                form_object(
                    &format!("-2 60 {:.3} 112", w + 2.0),
                    "",
                    &format!(
                        "0 0 10 10 re f BT /F1 12 Tf 14 TL 0 100 Td (The patient was seen on the ward today.) Tj T* (Name: ) Tj ({name}) Tj ( born in Leeds, seen twice.) Tj T* (Discharged home with advice to rest.) Tj ET"
                    ),
                ),
            ])
        };
        for name in [SHORT, LONG] {
            assert_eq!(applied(&build(name), name), Err("redaction-incomplete"), "{name}");
        }
    }
}

/// Which originals the draw graph keeps: those an annotation still draws where no mark
/// reaches, and no others.
mod graph {
    use super::*;

    /// Page 1 draws a form under a mark; an annotation on `page` (0 or 1) at `rect` draws the
    /// same form in its appearance.
    fn drawn_by_an_annotation(page: usize, rect: &str) -> Document {
        drawn_by(page, rect, "")
    }

    /// As [`drawn_by_an_annotation`], the annotation's dictionary holding `extra` too.
    fn drawn_by(page: usize, rect: &str, extra: &str) -> Document {
        let annotation = format!("<< /Type /Annot /Subtype /Stamp /Rect [{rect}] /AP << /N 9 0 R >> {extra} >>");
        let resources = format!("<< {HELVETICA} /XObject << /Fm1 7 0 R >> >>");
        let annots = |p: usize| if p == page { " /Annots [8 0 R]" } else { "" };
        let page_with = |contents: u32, p: usize| {
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {contents} 0 R /Resources {resources}{} >>",
                annots(p)
            )
        };
        open(&file(&[
            "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            page_with(5, 0),
            page_with(6, 1),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            content_object("BT /F1 12 Tf 72 740 Td (Page two heading) Tj ET"),
            form_object(
                "0 0 468 40",
                "",
                "BT /F1 12 Tf 0 20 Td (Patient: SECRET-ap-1 seen today.) Tj ET",
            ),
            annotation,
            String::from_utf8(stream_body(
                "/Type /XObject /Subtype /Form /BBox [0 0 468 40] /Resources << /XObject << /Fm1 7 0 R >> >>",
                b"/Fm1 Do",
            ))
            .unwrap(),
        ]))
        .with_appearances(AnnotationAppearances)
    }

    #[test]
    fn an_appearance_on_an_unmarked_page_keeps_the_original() {
        let mut doc = drawn_by_an_annotation(1, "72 300 540 340");
        redact(&mut doc, 0, &[("SECRET-ap-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-ap-1"));
        assert!(reachable(&doc).contains(&7));
    }

    /// An annotation whose rectangle meets the mark doesn't keep the original: its appearance
    /// stops naming it.
    #[test]
    fn an_appearance_under_the_mark_does_not_keep_the_original() {
        let mut doc = drawn_by_an_annotation(0, "72 690 540 730");
        redact(&mut doc, 0, &[("SECRET-ap-1", 0)]).unwrap();
        assert!(!reachable(&doc).contains(&7));
        assert!(!reachable_streams_hold(&doc, "SECRET-ap-1"));
    }

    /// A hidden annotation (`/F` 2) draws nothing, so it doesn't keep the original either.
    #[test]
    fn a_hidden_appearance_does_not_keep_the_original() {
        let mut doc = drawn_by(1, "72 300 540 340", "/F 2");
        redact(&mut doc, 0, &[("SECRET-ap-1", 0)]).unwrap();
        assert!(!reachable(&doc).contains(&7));
        assert!(!reachable_streams_hold(&doc, "SECRET-ap-1"));
    }

    /// The trailer names the page's original content stream, which no edit of an object can
    /// take out: the check finds it reachable and applying is refused.
    #[test]
    fn an_original_the_trailer_reaches_is_refused() {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} >>")),
            content_object("BT /F1 12 Tf 72 700 Td (Name: SECRET-trailer-1 here.) Tj ET"),
        ];
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let mut doc = open(&classic_with_root(&refs, "/Private 4 0 R")).with_appearances(AnnotationAppearances);
        let err = redact(&mut doc, 0, &[("SECRET-trailer-1", 0)]).unwrap_err();
        assert!(
            matches!(
                err,
                laminapdf_ops::Error::RedactionIncomplete {
                    reason: "an object it replaced is still reachable",
                    ..
                }
            ),
            "{err}"
        );
    }
}

/// What can't be copied safely yet is refused, and nothing changes.
mod refusals {
    use super::*;

    fn reason(err: &laminapdf_ops::Error) -> &'static str {
        match err {
            laminapdf_ops::Error::RedactionIncomplete { reason, .. } => reason,
            other => panic!("{other}"),
        }
    }

    /// A one-page file drawing a form with dictionary entries `dict` and content `content` at
    /// (72, 690).
    fn with_form(dict: &str, resources: &str, content: &str, extra: &[String]) -> Document {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, "<< /XObject << /Fm1 5 0 R >> >>"),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            String::from_utf8(stream_body(
                &format!(
                    "/Type /XObject /Subtype /Form /BBox [0 0 300 50] {dict} /Resources << {HELVETICA} {resources} >>"
                ),
                content.as_bytes(),
            ))
            .unwrap(),
        ];
        objects.extend(extra.iter().cloned());
        open(&file(&objects)).with_appearances(AnnotationAppearances)
    }

    fn refused(mut doc: Document, why: &str) {
        let before = snapshot(&doc);
        let quads = quads_of(&doc, 0, "SECRET-refused-1", 0);
        let marks = mark(&mut doc, 0, vec![RedactArea::text(quads)]);
        let marked = snapshot(&doc);
        assert_ne!(marked, before);
        let err = apply(&mut doc, &marks).unwrap_err();
        assert_eq!(reason(&err), why);
        assert_eq!(snapshot(&doc), marked);
    }

    const TEXT: &str = "BT /F1 12 Tf 10 20 Td (Name: SECRET-refused-1 here.) Tj ET";

    #[test]
    fn a_transparency_group_drawn_with_transparency_is_refused() {
        refused(
            with_form(
                "/Group << /S /Transparency >>",
                "/ExtGState << /Half << /ca 0.5 >> >>",
                &format!("/Half gs {TEXT}"),
                &[],
            ),
            "a mark reaches into a form that can't be copied",
        );
    }

    #[test]
    fn a_form_with_structure_is_refused() {
        refused(
            with_form("/StructParents 3", "", TEXT, &[]),
            "a mark reaches into a form that can't be copied",
        );
    }

    #[test]
    fn a_form_that_restores_a_state_it_did_not_save_is_refused() {
        refused(
            with_form("", "", &format!("Q {TEXT}"), &[]),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A form that leaves its text object open: there is no one right place to close it.
    #[test]
    fn a_form_that_leaves_a_text_object_open_is_refused() {
        refused(
            with_form("", "", "BT /F1 12 Tf 10 20 Td (Name: SECRET-refused-1 here.) Tj", &[]),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A form whose resources name a form without resources of its own: the inner one reads the
    /// outer one's, which a copy in the page can't keep.
    #[test]
    fn a_form_whose_resources_lend_to_another_is_refused() {
        refused(
            with_form(
                "",
                "/XObject << /In 6 0 R >>",
                &format!("{TEXT} /In Do"),
                &[String::from_utf8(stream_body(
                    "/Type /XObject /Subtype /Form /BBox [0 0 10 10]",
                    b"BT /F1 12 Tf 0 0 Td (x) Tj ET",
                ))
                .unwrap()],
            ),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A transparency group drawn opaque, with opaque content, is copied like any form.
    #[test]
    fn an_opaque_transparency_group_is_copied() {
        let mut doc = with_form("/Group << /S /Transparency >>", "", TEXT, &[]);
        redact(&mut doc, 0, &[("SECRET-refused-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-refused-1"));
        assert!(!reachable(&doc).contains(&5));
    }

    /// A form that draws itself: a reader skips the inner `Do`, but the copy in the page would
    /// draw the original there, with the marked text.
    #[test]
    fn a_form_that_draws_itself_is_refused() {
        refused(
            with_form("", "/XObject << /Me 5 0 R >>", &format!("{TEXT} /Me Do"), &[]),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// The same where the inner drawing lies outside the mark, so no later round copies it.
    #[test]
    fn a_form_that_draws_itself_outside_the_mark_is_refused() {
        refused(
            with_form(
                "",
                "/XObject << /Me 5 0 R >>",
                &format!("{TEXT} q 1 0 0 1 0 30 cm /Me Do Q"),
                &[],
            ),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A form that draws itself through another form.
    #[test]
    fn a_form_drawn_again_by_the_form_it_draws_is_refused() {
        refused(
            with_form(
                "",
                "/XObject << /In 6 0 R >>",
                &format!("{TEXT} q 1 0 0 1 0 30 cm /In Do Q"),
                &[form_object("0 0 300 50", "/XObject << /Out 5 0 R >>", "/Out Do")],
            ),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A form drawing an `XObject` its resources lack: in the page the name must still find
    /// nothing, not the page's `XObject` of that name.
    #[test]
    fn a_name_the_form_lacks_still_finds_nothing_in_the_copy() {
        // The page holds an `/Im9`, which the copy must not borrow.
        let mut doc = open(&file(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, "<< /XObject << /Fm1 5 0 R /Im9 6 0 R >> >>"),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            form_object("0 0 300 50", "", &format!("{TEXT} /Im9 Do")),
            form_object("0 0 300 50", "", "BT /F1 12 Tf 10 30 Td (Borrowed words) Tj ET"),
        ]))
        .with_appearances(AnnotationAppearances);
        redact(&mut doc, 0, &[("SECRET-refused-1", 0)]).unwrap();
        let text = page_text(&doc, 0);
        assert!(
            !text.contains("SECRET-refused-1") && !text.contains("Borrowed"),
            "{text}"
        );
    }

    /// Marked content with an MCID in a form belongs to the structure tree through the form.
    #[test]
    fn a_form_whose_content_has_structure_is_refused() {
        refused(
            with_form("", "", &format!("/P << /MCID 0 >> BDC {TEXT} EMC"), &[]),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// An inline image naming a colour space of the form's resources: the name is inside the
    /// image's bytes, which can't be renamed.
    #[test]
    fn an_inline_image_naming_the_form_s_colour_space_is_refused() {
        refused(
            with_form(
                "",
                "/ColorSpace << /Cs1 /DeviceRGB >>",
                &format!("{TEXT} q 10 0 0 10 0 0 cm BI /W 1 /H 1 /CS /Cs1 /BPC 8 ID \u{0}\u{0}\u{0} EI Q"),
                &[],
            ),
            "a mark reaches into a form that can't be copied",
        );
    }

    /// A `Do` inside a text object, where none may stand: it belongs to the text object, so it
    /// isn't copied, and the page's own check refuses the mark that reaches into it.
    #[test]
    fn a_form_drawn_inside_a_text_object_is_refused() {
        let doc = open(&file(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, "<< /XObject << /Fm1 5 0 R >> >>"),
            content_object("BT 1 0 0 1 72 690 Tm /Fm1 Do ET q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            form_object("0 0 300 50", "", TEXT),
        ]))
        .with_appearances(AnnotationAppearances);
        refused(doc, "a mark reaches into a form");
    }

    /// A PostScript `XObject` on an edited page goes: nothing can say what it draws.
    #[test]
    fn a_postscript_xobject_on_an_edited_page_goes() {
        let bytes = file(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} /XObject << /Ps1 5 0 R >> >>")),
            content_object("/Ps1 Do BT /F1 12 Tf 72 700 Td (Name: SECRET-ps-1 here.) Tj ET"),
            String::from_utf8(stream_body("/Type /XObject /Subtype /PS", b"(SECRET-ps-2) show")).unwrap(),
        ]);
        let mut doc = open(&bytes).with_appearances(AnnotationAppearances);
        redact(&mut doc, 0, &[("SECRET-ps-1", 0)]).unwrap();
        assert!(!String::from_utf8_lossy(&content(&doc, 0)).contains("Ps1 Do"));
        assert!(!reachable(&doc).contains(&5));
    }
}

/// What review round 1 found: copies that drew differently from the form, work that grew
/// faster than the page, and originals kept by drawings no one sees.
mod round_one {
    use super::*;

    const TEXT: &str = "BT /F1 12 Tf 10 20 Td (Name: SECRET-r1-1 here.) Tj ET";

    /// A one-page file drawing form object 5 (`dict` and `resources` its own) through
    /// `placement`, with `page` added to the page's resources and `extra` objects from 6 on.
    fn with(placement: &str, dict: &str, resources: &str, content: &str, page: &str, extra: &[String]) -> Document {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< /XObject << /Fm1 5 0 R >> {page} >>")),
            content_object(&format!("q {placement} cm /Fm1 Do Q")),
            String::from_utf8(stream_body(
                &format!(
                    "/Type /XObject /Subtype /Form /BBox [0 0 300 50] {dict} /Resources << {HELVETICA} {resources} >>"
                ),
                content.as_bytes(),
            ))
            .unwrap(),
        ];
        objects.extend(extra.iter().cloned());
        open(&file(&objects)).with_appearances(AnnotationAppearances)
    }

    const SHADING: &str = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 300 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>";

    fn clips(doc: &Document) -> usize {
        String::from_utf8_lossy(&content(doc, 0)).matches("W\nn").count()
    }

    /// `sh` fills the clip, so what the form draws is only known inside its box: the copy keeps
    /// the box as a clip, or the shading would flood the page.
    #[test]
    fn a_form_painting_a_shading_keeps_its_box() {
        let mut doc = with(
            "1 0 0 1 72 600",
            "",
            &format!("/Shading << /Sh0 {SHADING} >>"),
            &format!("q /Sh0 sh Q {TEXT}"),
            "",
            &[],
        );
        redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap();
        assert_eq!(clips(&doc), 1, "{}", String::from_utf8_lossy(&content(&doc, 0)));
    }

    /// The same shading one form further in: the outer copy keeps its box too.
    #[test]
    fn a_form_drawing_a_form_that_paints_a_shading_keeps_its_box() {
        let inner = String::from_utf8(stream_body(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 300 50] /Resources << {HELVETICA} /Shading << /Sh0 {SHADING} >> >>"),
            format!("q /Sh0 sh Q {TEXT}").as_bytes(),
        ))
        .unwrap();
        let mut doc = with("1 0 0 1 72 600", "", "/XObject << /In 6 0 R >>", "/In Do", "", &[inner]);
        redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap();
        assert_eq!(clips(&doc), 2, "{}", String::from_utf8_lossy(&content(&doc, 0)));
    }

    /// A pattern's space is its parent stream's default space: copied into the page through a
    /// translation, the pattern would move under what it fills, so applying is refused.
    #[test]
    fn a_pattern_in_a_form_drawn_through_a_transformation_is_refused() {
        let pattern = format!("<< /PatternType 2 /Shading {SHADING} >>");
        let content = format!("/Pattern cs /P0 scn 0 0 300 8 re f 0 g {TEXT}");
        let mut doc = with(
            "1 0 0 1 150 600",
            "",
            &format!("/Pattern << /P0 {pattern} >>"),
            &content,
            "",
            &[],
        );
        let err = redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap_err();
        assert_eq!(err.code(), "redaction-incomplete", "{err}");
        // Drawn where the form's space is the page's, the pattern stays put and the copy is made.
        let mut doc = with(
            "1 0 0 1 0 0",
            "",
            &format!("/Pattern << /P0 {pattern} >>"),
            &content,
            "",
            &[],
        );
        redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-r1-1"));
    }

    /// A pattern in the form's resources with no resources of its own reads its caller's; in
    /// the page it would read the page's.
    #[test]
    fn a_form_whose_pattern_has_no_resources_is_refused() {
        let pattern = String::from_utf8(stream_body(
            "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10",
            b"0 0 5 5 re f",
        ))
        .unwrap();
        let mut doc = with(
            "1 0 0 1 0 0",
            "",
            "/Pattern << /P0 6 0 R >>",
            &format!("/Pattern cs /P0 scn 0 0 300 8 re f 0 g {TEXT}"),
            "",
            &[pattern],
        );
        let err = redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap_err();
        assert!(
            matches!(
                err,
                laminapdf_ops::Error::RedactionIncomplete {
                    reason: "a mark reaches into a form that can't be copied",
                    ..
                }
            ),
            "{err}"
        );
    }

    /// Fan-out: each level draws the next twice, fourteen deep (16,383 drawings). The copies a
    /// page takes are capped, so applying stops after the eleventh round instead of copying
    /// them all, each copy splicing the whole page again.
    #[test]
    fn forms_that_fan_out_stop_at_the_work_limit() {
        let depth = 14;
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} /XObject << /X 5 0 R >> >>")),
            content_object("q 1 0 0 1 72 600 cm /X Do Q"),
        ];
        for k in 0..depth {
            let (resources, body): (String, &[u8]) = if k + 1 < depth {
                (format!("/XObject << /X {} 0 R >>", 6 + k), b"/X Do /X Do")
            } else {
                (String::new(), b"BT /F1 12 Tf 0 50 Td (Leaf SECRET-fan-1 here.) Tj ET")
            };
            objects.push(
                String::from_utf8(stream_body(
                    &format!(
                        "/Type /XObject /Subtype /Form /BBox [0 0 400 100] /Resources << {HELVETICA} {resources} >>"
                    ),
                    body,
                ))
                .unwrap(),
            );
        }
        let mut doc = open(&file(&objects)).with_appearances(AnnotationAppearances);
        let marks = mark(
            &mut doc,
            0,
            vec![RedactArea::area(laminapdf_model::UserSpaceRect::from_corners(
                60.0, 640.0, 300.0, 670.0,
            ))],
        );
        let err = apply(&mut doc, &marks).unwrap_err();
        assert!(
            matches!(
                err,
                laminapdf_ops::Error::RedactionIncomplete {
                    reason: "its marks reach more drawings of forms than applying copies",
                    ..
                }
            ),
            "{err}"
        );
    }

    /// An inline image with a device colour space in a form whose resources hold colour spaces
    /// is copied: only a name the form's resources hold can't be renamed inside the image.
    #[test]
    fn an_inline_image_with_a_device_colour_space_is_copied() {
        let mut doc = with(
            "1 0 0 1 72 600",
            "",
            "/ColorSpace << /Cs1 /DeviceRGB >>",
            &format!(
                "/Cs1 cs 0 0 1 sc {TEXT} q 10 0 0 10 200 0 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID \u{0}\u{0}\u{0} EI Q"
            ),
            "",
            &[],
        );
        redact(&mut doc, 0, &[("SECRET-r1-1", 0)]).unwrap();
        assert!(!page_text(&doc, 0).contains("SECRET-r1-1"));
    }

    /// Page 1 draws form 7 under a mark; page 2's annotation `annotation` (object 8) draws it
    /// through appearance 9; `extra` from object 10 on.
    fn drawn_on_page_two(annotation: &str, catalog: &str, page_two: &str, extra: &[String]) -> Document {
        let resources = format!("<< {HELVETICA} /XObject << /Fm1 7 0 R >> >>");
        let mut objects = vec![
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources {resources} >>"),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources {resources} {page_two} >>"
            ),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            content_object("BT /F1 12 Tf 72 740 Td (Page two heading) Tj ET"),
            form_object(
                "0 0 468 40",
                "",
                "BT /F1 12 Tf 0 20 Td (Patient: SECRET-r1-2 seen today.) Tj ET",
            ),
            annotation.to_owned(),
            String::from_utf8(stream_body(
                "/Type /XObject /Subtype /Form /BBox [0 0 468 40] /Resources << /XObject << /Fm1 7 0 R >> >>",
                b"/Fm1 Do",
            ))
            .unwrap(),
        ];
        objects.extend(extra.iter().cloned());
        open(&file(&objects)).with_appearances(AnnotationAppearances)
    }

    /// An annotation no one sees (an empty rectangle, one off the page) draws nothing, so it
    /// keeps no original.
    #[test]
    fn appearances_no_one_sees_keep_no_original() {
        for (label, rect) in [("empty", "72 300 72 300"), ("off the page", "-900 -900 -800 -880")] {
            let annotation = format!("<< /Type /Annot /Subtype /Stamp /Rect [{rect}] /AP << /N 9 0 R >> >>");
            let mut doc = drawn_on_page_two(&annotation, "", "/Annots [8 0 R]", &[]);
            redact(&mut doc, 0, &[("SECRET-r1-2", 0)]).unwrap();
            assert!(!reachable(&doc).contains(&7), "{label}");
        }
    }

    /// A shading pattern's graphics state may hold a soft mask whose group draws the form: the
    /// graph follows it, so the original stays for page 2.
    #[test]
    fn a_soft_mask_of_a_shading_pattern_keeps_the_original() {
        let pattern = format!(
            "<< /PatternType 2 /Shading {SHADING} /ExtGState << /SMask << /Type /Mask /S /Luminosity /G 7 0 R >> >> >>"
        );
        let resources = format!("<< {HELVETICA} /XObject << /Fm1 7 0 R >> /Pattern << /P0 {pattern} >> >>");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources << {HELVETICA} /XObject << /Fm1 7 0 R >> >> >>"
            ),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources {resources} >>"),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            content_object("/Pattern cs /P0 scn 72 300 400 40 re f"),
            form_object(
                "0 0 468 40",
                "",
                "BT /F1 12 Tf 0 20 Td (Patient: SECRET-r1-3 seen today.) Tj ET",
            ),
        ];
        let mut doc = open(&file(&objects)).with_appearances(AnnotationAppearances);
        redact(&mut doc, 0, &[("SECRET-r1-3", 0)]).unwrap();
        assert!(reachable(&doc).contains(&7));
    }

    /// Another tool's mark and an annotation on page 2 share one appearance-states dictionary
    /// (object 10): applying the mark leaves page 2's annotation its appearance.
    #[test]
    fn a_states_dictionary_shared_with_a_kept_annotation_stays() {
        let resources = format!("<< {HELVETICA} >>");
        let on = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10]",
            b"0 0 10 10 re f",
        ))
        .unwrap();
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources {resources} /Annots [7 0 R] >>"
            ),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources {resources} /Annots [8 0 R] >>"
            ),
            content_object("BT /F1 12 Tf 72 700 Td (Name: SECRET-r1-4 here.) Tj ET"),
            content_object("BT /F1 12 Tf 72 740 Td (Page two heading) Tj ET"),
            "<< /Type /Annot /Subtype /Redact /Rect [100 695 200 712] /AP << /N 10 0 R >> >>".to_owned(),
            "<< /Type /Annot /Subtype /Stamp /Rect [72 300 82 310] /AS /On /AP << /N 10 0 R >> >>".to_owned(),
            on,
            "<< /On 9 0 R >>".to_owned(),
        ];
        let mut doc = open(&file(&objects)).with_appearances(AnnotationAppearances);
        let marks: Vec<AnnotId> = laminapdf_ops::redaction_marks(&doc)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(marks.len(), 1);
        apply(&mut doc, &marks).unwrap();
        let reach = reachable(&doc);
        assert!(reach.contains(&10) && reach.contains(&9), "{reach:?}");
    }
}

/// Review round 2: what an annotation may still show, and what a copy's bounds miss.
mod round_two {
    use super::*;

    /// Page 1 draws form 7 under a mark; page 2's annotation 8 (`flags`, `rect`, `extra`)
    /// has form 7 itself as its appearance.
    fn appearance_is_the_form(flags: u32, rect: &str, extra: &str, catalog: &str) -> Document {
        let resources = format!("<< {HELVETICA} /XObject << /Fm1 7 0 R >> >>");
        open(&file(&[
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources {resources} >>"),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources {resources} /Annots [8 0 R] >>"),
            content_object("q 1 0 0 1 72 690 cm /Fm1 Do Q"),
            content_object("BT /F1 12 Tf 72 740 Td (Page two heading) Tj ET"),
            form_object("0 0 468 40", "", "BT /F1 12 Tf 0 20 Td (Patient: SECRET-r2-1 seen today.) Tj ET"),
            format!("<< /Type /Annot /Subtype /Stamp /Rect [{rect}] /F {flags} /AP << /N 7 0 R >> {extra} >>"),
            "<< /Type /OCG /Name (Layer) >>".to_owned(),
        ]))
        .with_appearances(AnnotationAppearances)
    }

    fn annotation(doc: &Document) -> laminapdf_cos::Dict {
        doc.object(8).unwrap().as_dict().unwrap().clone()
    }

    /// Not viewed but printed (`/F` 36): it is drawn on paper, so it keeps the original.
    #[test]
    fn a_printed_annotation_keeps_the_original() {
        let mut doc = appearance_is_the_form(36, "72 300 540 340", "", "");
        redact(&mut doc, 0, &[("SECRET-r2-1", 0)]).unwrap();
        assert!(reachable(&doc).contains(&7));
        assert!(annotation(&doc).get("AP").is_some());
    }

    /// A hidden annotation keeps nothing; its appearance goes whole, never left without `/N`.
    #[test]
    fn a_hidden_annotation_loses_its_whole_appearance() {
        for (flags, rect) in [(2, "72 300 540 340"), (4, "72 900 540 940")] {
            let mut doc = appearance_is_the_form(flags, rect, "", "");
            redact(&mut doc, 0, &[("SECRET-r2-1", 0)]).unwrap();
            assert!(!reachable(&doc).contains(&7), "{flags}");
            assert!(annotation(&doc).get("AP").is_none(), "{flags}: {:?}", annotation(&doc));
        }
    }

    /// Whether these show can't be told (a layer the reader can turn on, a rectangle off the
    /// crop box that doesn't zoom or turn with the page, an annotation not viewed and not
    /// printed): applying neither keeps nor deletes what they draw, it refuses.
    #[test]
    fn an_annotation_that_may_show_refuses_the_apply() {
        let layer = "/OCProperties << /OCGs [9 0 R] /D << /OFF [9 0 R] /Order [9 0 R] >> >>";
        for (label, flags, rect, extra, catalog) in [
            ("layer off", 4, "72 300 540 340", "/OC 9 0 R", layer),
            ("no zoom off the crop box", 4 | 8, "72 793 472 828", "", ""),
            ("not viewed", 32, "72 300 540 340", "", ""),
        ] {
            let mut doc = appearance_is_the_form(flags, rect, extra, catalog);
            let quads = quads_of(&doc, 0, "SECRET-r2-1", 0);
            let marks = mark(&mut doc, 0, vec![RedactArea::text(quads)]);
            let marked = snapshot(&doc);
            let err = apply(&mut doc, &marks).unwrap_err();
            assert!(
                matches!(
                    err,
                    laminapdf_ops::Error::RedactionIncomplete {
                        reason: "an annotation that may be shown draws something it replaced",
                        ..
                    }
                ),
                "{label}: {err}"
            );
            assert_eq!(snapshot(&doc), marked, "{label}");
        }
    }

    /// A one-page file drawing form 5 through `placement`, with `page` added to the page's
    /// resources, `before` drawn before the form, and objects from 6 on.
    fn one(placement: &str, before: &str, page: &str, resources: &str, content: &str, extra: &[String]) -> Document {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page_object(4, &format!("<< {HELVETICA} /XObject << /Fm1 5 0 R >> {page} >>")),
            content_object(&format!("{before} q {placement} cm /Fm1 Do Q")),
            String::from_utf8(stream_body(
                &format!("/Type /XObject /Subtype /Form /BBox [-5 -5 400 30] /Resources << {HELVETICA} {resources} >>"),
                content.as_bytes(),
            ))
            .unwrap(),
        ];
        objects.extend(extra.iter().cloned());
        open(&file(&objects)).with_appearances(AnnotationAppearances)
    }

    const NAME: &str = "BT /F1 12 Tf 0 0 Td (Name SECRET-r2-2 here) Tj ET";

    fn clips(doc: &Document) -> usize {
        String::from_utf8_lossy(&content(doc, 0)).matches("W\nn").count()
    }

    /// Text whose ink the recorded bounds don't hold keeps the box: stroked text (`Tr` 1) with
    /// a wide line, text shown in the font a graphics state sets, and text shown in the font
    /// the page set before the form.
    #[test]
    fn text_the_bounds_may_not_hold_keeps_the_box() {
        for (label, before, resources, body) in [
            ("stroked", "", "", format!("20 w 1 Tr {NAME}")),
            (
                "font of a graphics state",
                "",
                "/ExtGState << /G0 << /Font [6 0 R 12] >> >>",
                format!("BT /F1 12 Tf ET /G0 gs BT 0 20 Td (a) Tj ET {NAME}"),
            ),
            (
                "font of the page",
                "BT /F1 12 Tf ET",
                "",
                format!("BT 0 20 Td (a) Tj ET {NAME}"),
            ),
        ] {
            let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned();
            let mut doc = one("1 0 0 1 72 690", before, "", resources, &body, &[font]);
            redact(&mut doc, 0, &[("SECRET-r2-2", 0)]).unwrap();
            assert_eq!(
                clips(&doc),
                1,
                "{label}: {}",
                String::from_utf8_lossy(&content(&doc, 0))
            );
        }
    }

    /// A pattern chosen with `sc` (which lenient readers paint), or inherited from the page,
    /// in a form drawn through a transformation: the pattern would shift, so applying is
    /// refused.
    #[test]
    fn a_pattern_by_sc_or_from_the_page_through_a_transformation_is_refused() {
        let tiling = String::from_utf8(stream_body(
            "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << >>",
            b"0 0 5 5 re f",
        ))
        .unwrap();
        for (label, before, page, resources, content) in [
            (
                "sc",
                "",
                "",
                "/Pattern << /P0 6 0 R >>",
                format!("/Pattern cs /P0 sc 0 0 100 10 re f 0 g {NAME}"),
            ),
            (
                "from the page",
                "/Pattern cs /P0 scn",
                "/Pattern << /P0 6 0 R >>",
                "",
                format!("0 0 100 10 re f 0 g {NAME}"),
            ),
        ] {
            let mut doc = one(
                "2 0 0 2 72 600",
                before,
                page,
                resources,
                &content,
                std::slice::from_ref(&tiling),
            );
            let err = redact(&mut doc, 0, &[("SECRET-r2-2", 0)]).unwrap_err();
            assert_eq!(err.code(), "redaction-incomplete", "{label}: {err}");
        }
    }

    /// An inline image naming the form's colour space where the simple reading misses it (an
    /// indexed space's base, a key holding "ID" before it), and a form whose colour spaces
    /// replace a device space (`/DefaultGray`): copying would change what the image draws.
    #[test]
    fn colour_spaces_an_inline_image_reads_from_the_form_are_refused() {
        let named = "/ColorSpace << /CS0 [/CalRGB << /WhitePoint [0.95 1 1.09] >>] >>";
        for (label, resources, image) in [
            (
                "indexed base",
                named,
                "BI /W 1 /H 1 /BPC 8 /CS [/I /CS0 0 <ff>] ID x EI",
            ),
            (
                "key holding ID",
                named,
                "BI /W 1 /H 1 /BPC 8 /DP << /GIDS 1 >> /CS /CS0 ID xyz EI",
            ),
            (
                "default space",
                "/ColorSpace << /DefaultGray [/CalGray << /WhitePoint [0.95 1 1.09] >>] >>",
                "BI /W 1 /H 1 /BPC 8 /CS /G ID x EI",
            ),
        ] {
            let content = format!("q 10 0 0 10 0 15 cm {image} Q {NAME}");
            let mut doc = one(
                "1 0 0 1 72 690",
                "",
                "/ColorSpace << /CS0 /DeviceGray >>",
                resources,
                &content,
                &[],
            );
            let err = redact(&mut doc, 0, &[("SECRET-r2-2", 0)]).unwrap_err();
            assert_eq!(err.code(), "redaction-incomplete", "{label}: {err}");
        }
    }

    /// A shading pattern in the form whose graphics state's soft mask group has no resources of
    /// its own: in the page it would read the page's.
    #[test]
    fn a_shading_pattern_s_soft_mask_without_resources_is_refused() {
        let pattern = "<< /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] /Function << /FunctionType 2 /Domain [0 1] /N 1 >> >> /ExtGState << /SMask << /S /Luminosity /G 6 0 R >> >> >>";
        let group = String::from_utf8(stream_body(
            "/Type /XObject /Subtype /Form /BBox [0 0 612 792]",
            b"1 g 0 0 612 792 re f",
        ))
        .unwrap();
        let mut doc = one(
            "1 0 0 1 0 0",
            "",
            "",
            &format!("/Pattern << /P0 {pattern} >>"),
            &format!("/Pattern cs /P0 scn 0 0 100 10 re f 0 g q 1 0 0 1 72 690 cm {NAME} Q"),
            &[group],
        );
        let err = redact(&mut doc, 0, &[("SECRET-r2-2", 0)]).unwrap_err();
        assert!(
            matches!(
                err,
                laminapdf_ops::Error::RedactionIncomplete {
                    reason: "a mark reaches into a form that can't be copied",
                    ..
                }
            ),
            "{err}"
        );
    }
}
