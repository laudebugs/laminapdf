//! Review round 2 of E11h.

use laminapdf_ops::{KeptKind, RemovedKind};

use super::{GROUP, OFF, kept, lines, page, strip};

const OC: &str = "/Properties << /oc 6 0 R >>";

pub(super) fn content(doc: &laminapdf_ops::Document) -> String {
    let pages = doc.pages().unwrap();
    String::from_utf8_lossy(&doc.page_content(pages.get(0).unwrap().cos()).unwrap()).into_owned()
}

/// The content's operators, without their operands, joined by spaces.
pub(super) fn keywords(doc: &laminapdf_ops::Document) -> String {
    let text = content(doc);
    let mut out = Vec::new();
    for item in laminapdf_content::ContentIter::new(text.as_bytes()) {
        if let Ok(laminapdf_content::Lexed::Op(op)) = item {
            out.push(String::from_utf8_lossy(op.operator.keyword()).into_owned());
        }
    }
    out.join(" ")
}

/// M1: a clip ended inside an off layer still clips.
#[test]
fn a_clip_inside_an_off_layer_still_clips() {
    for source in [
        "q 0 0 10 10 re /OC /oc BDC W n EMC BT /F1 12 Tf 72 700 Td (CLIPPEDAWAY) Tj ET Q",
        "q 0 0 10 10 re W /OC /oc BDC n EMC BT /F1 12 Tf 72 700 Td (CLIPPED) Tj ET Q",
    ] {
        let mut doc = page(source, OC, OFF, "", &[GROUP]);
        strip(&mut doc);
        let ops = keywords(&doc);
        assert!(ops.starts_with("q re") && ops.contains("W n BT"), "{source}: {ops}");
    }
}

/// M1: a path ended without painting inside an off layer stays ended: the next path doesn't
/// join it and paint it.
#[test]
fn a_path_ended_inside_an_off_layer_stays_ended() {
    let mut doc = page(
        "1 0 0 rg 0 0 100 100 re /OC /oc BDC n EMC 200 200 50 50 re f",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    strip(&mut doc);
    assert_eq!(keywords(&doc), "rg re n re f");
}

/// M4: a path built inside an off layer and painted outside it is painted, so it stays.
#[test]
fn a_path_painted_outside_an_off_layer_stays() {
    for (source, want) in [
        ("1 0 0 rg /OC /oc BDC 100 100 200 200 re EMC f", "rg BDC re EMC f"),
        ("10 10 m /OC /oc BDC 300 300 l EMC 400 10 l S", "m BDC l EMC l S"),
    ] {
        let mut doc = page(source, OC, OFF, "", &[GROUP]);
        strip(&mut doc);
        assert_eq!(keywords(&doc), want, "{source}");
    }
}

/// M4 (tightened): a path painted inside an off layer ends unpainted.
#[test]
fn a_path_painted_inside_an_off_layer_ends_unpainted() {
    let mut doc = page("100 100 200 200 re /OC /oc BDC f EMC", OC, OFF, "", &[GROUP]);
    strip(&mut doc);
    assert_eq!(keywords(&doc), "re n");
}

/// M3a: a sequence that keeps some content but loses other content loses its replacement text.
#[test]
fn a_sequence_that_loses_some_content_loses_its_actual_text() {
    let mut doc = page(
        "/Span <</ActualText (WRAPSECRET)>> BDC BT /F1 12 Tf 72 700 Td 0 g (Kept) Tj ET \
         BT /F1 12 Tf 72 600 Td 1 1 1 rg (whiteSECRET) Tj ET EMC",
        "",
        "",
        "",
        &[],
    );
    let report = strip(&mut doc);
    assert!(!content(&doc).contains("WRAPSECRET"), "{}", content(&doc));
    assert_eq!(lines(&doc), [vec!["Kept".to_owned()]]);
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::AlternateText)
    );
}

/// A tagged page drawing `content`, whose MCID 0 a `/Span` (object 9) owns under a `/Figure`
/// (object 8) with replacement text.
fn tagged(content: &str) -> laminapdf_ops::Document {
    let stream = String::from_utf8(laminapdf_test_fixtures::stream_body("", content.as_bytes())).unwrap();
    laminapdf_ops::Document::open(
        laminapdf_test_fixtures::classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 6 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /StructParents 0 \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
                &stream,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
                "<< /Type /StructTreeRoot /K [8 0 R] /ParentTree 7 0 R /ParentTreeNextKey 1 >>",
                "<< /Nums [0 [9 0 R]] >>",
                "<< /Type /StructElem /S /Figure /P 6 0 R /K [9 0 R] /ActualText (PARENTSECRET) /Alt (PARENTALT) >>",
                "<< /Type /StructElem /S /Span /P 8 0 R /Pg 3 0 R /K 0 >>",
            ],
            "",
        ),
        laminapdf_cos::OpenOptions::default(),
    )
    .unwrap()
}

/// M3b: a parent element's replacement text goes when content below it went.
#[test]
fn a_parent_elements_replacement_text_goes_too() {
    let mut doc = tagged("/Span <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td 0 g (Kept ) Tj 1 1 1 rg (white) Tj ET EMC");
    let report = strip(&mut doc);
    let parent = String::from_utf8_lossy(&doc.object(8).unwrap().to_bytes()).into_owned();
    assert!(
        !parent.contains("PARENTSECRET") && !parent.contains("PARENTALT"),
        "{parent}"
    );
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::AlternateText && r.object == Some(8))
    );
}

/// M3c: replacement text a form's structure carries for content that went is listed when it
/// stays.
#[test]
fn a_forms_structure_text_is_listed_when_its_content_goes() {
    let form = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /StructParents 1 \
         /Resources << /Font << /F1 9 0 R >> /Properties << /oc 6 0 R >> >>",
        b"/OC /oc BDC /P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (FORMLAYER) Tj ET EMC EMC",
    ))
    .unwrap();
    let mut doc = page(
        "/Fm Do",
        "/XObject << /Fm 7 0 R >>",
        OFF,
        "",
        &[
            GROUP,
            &form,
            "<< /Type /StructElem /S /P /ActualText (FORMELEMSECRET) >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        ],
    );
    let report = strip(&mut doc);
    let cleared = report
        .hidden_content
        .iter()
        .any(|r| r.kind == RemovedKind::AlternateText);
    assert!(
        cleared || kept(&report, KeptKind::AlternateTextKept) > 0,
        "{:?}",
        report.hidden_kept
    );
}

/// N1: stroked text whose stroke reaches onto the page stays; so does a Type 3 glyph whose box
/// does.
#[test]
fn stroked_and_type3_text_reaching_onto_the_page_stays() {
    let mut doc = page("BT /F1 2 Tf 1 Tr 400 w -40 400 Td (W) Tj ET", "", "", "", &[]);
    strip(&mut doc);
    assert!(content(&doc).contains("(W)"), "{}", content(&doc));
    let glyph = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "",
        b"1000 0 0 0 30000 1000 d1 0 0 30000 1000 re f",
    ))
    .unwrap();
    let mut doc = page(
        "BT /T3 1 Tf -200 400 Td (a) Tj ET",
        "/Font << /T3 6 0 R >>",
        "",
        "",
        &[
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 30000 1000] /FontMatrix [0.001 0 0 0.001 0 0] \
             /CharProcs << /a 7 0 R >> /Encoding << /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] >>",
            &glyph,
        ],
    );
    strip(&mut doc);
    assert!(content(&doc).contains("(a)"), "{}", content(&doc));
}

/// N4: text under an annotation is counted by runs, like the other kinds.
#[test]
fn text_under_an_annotation_is_counted_by_runs() {
    let appearance = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 200 30]",
        b"0 g 0 0 200 30 re f",
    ))
    .unwrap();
    let mut doc = page(
        "BT /F1 12 Tf 72 700 Td (UNDERREDACT) Tj ET",
        "",
        "",
        "7 0 R",
        &[
            "<< /Type /Foo >>",
            "<< /Type /Annot /Subtype /Redact /Rect [60 690 260 720] /AP << /N 8 0 R >> >>",
            &appearance,
        ],
    );
    let report = strip(&mut doc);
    assert_eq!(kept(&report, KeptKind::CoveredByAnnotation), 1);
}

/// N5: an annotation whose normal appearance is in an off layer but whose down appearance shows
/// stays, and is listed.
#[test]
fn an_annotation_with_a_visible_down_appearance_stays() {
    let hidden = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 20] /OC 6 0 R",
        b"0 g 0 0 100 20 re f",
    ))
    .unwrap();
    let shown = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 20]",
        b"0 g 0 0 100 20 re f",
    ))
    .unwrap();
    let mut doc = page(
        "",
        "",
        OFF,
        "7 0 R",
        &[
            GROUP,
            "<< /Type /Annot /Subtype /Square /Rect [10 10 110 30] /AP << /N 8 0 R /D 9 0 R >> >>",
            &hidden,
            &shown,
        ],
    );
    let report = strip(&mut doc);
    assert!(!report.hidden_content.iter().any(|r| r.kind == RemovedKind::Annotation));
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::UndecidedLayer && k.object == Some(7))
    );
}

/// M4: a path that an earlier object began and whose painting goes with an off layer ends
/// unpainted, so the next path starts afresh.
#[test]
fn a_removed_path_that_continues_one_ends_it() {
    let mut doc = page(
        "10 10 m /OC /oc BDC 300 300 l S EMC 200 200 50 50 re f",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    strip(&mut doc);
    assert_eq!(keywords(&doc), "m n re f");
}
