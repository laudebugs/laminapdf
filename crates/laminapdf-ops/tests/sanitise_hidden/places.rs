//! Hidden content outside page content: tiling patterns and Type 3 glyph procedures, forms
//! that clip, a form's structure elements and the property lists the resources name.

use laminapdf_cos::Object;
use laminapdf_ops::{Document, KeptKind, RemovedKind, SanitiseReport};
use laminapdf_test_fixtures::{classic_with_root, stream_body};

use super::review2::content;
use super::{GROUP, OFF, has, kept, page, strip};

const OC: &str = "/Properties << /oc 6 0 R >>";

fn stream(dict: &str, data: &str) -> String {
    String::from_utf8(stream_body(dict, data.as_bytes())).unwrap()
}

/// The decoded content of the stream that is object `num`.
fn decoded(doc: &Document, num: u32) -> String {
    let object = doc.object(num).unwrap();
    let Object::Stream(s) = &*object else {
        panic!("object {num} is not a stream");
    };
    String::from_utf8_lossy(&doc.cos().decode_stream(s).unwrap()).into_owned()
}

/// Object `num` as it is written.
fn written(doc: &Document, num: u32) -> String {
    String::from_utf8_lossy(&doc.object(num).unwrap().to_bytes()).into_owned()
}

/// Whether anything a full rewrite would write (what the trailer reaches) holds `marker`.
fn leaks(doc: &Document, marker: &str) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut stack: Vec<Object> = doc.trailer().iter().map(|(_, v)| v.clone()).collect();
    while let Some(value) = stack.pop() {
        let value = match value {
            Object::Ref(r) if seen.insert(r.num) => (*doc.object(r.num).unwrap()).clone(),
            Object::Ref(_) => continue,
            other => other,
        };
        let mut bytes = Vec::new();
        match value {
            Object::Array(items) => stack.extend(items),
            Object::Dict(dict) => stack.extend(dict.iter().map(|(_, v)| v.clone())),
            Object::Stream(s) => {
                bytes = doc.cos().decode_stream(&s).unwrap();
                stack.extend(s.dict.iter().map(|(_, v)| v.clone()));
            }
            other => bytes = other.to_bytes(),
        }
        if bytes.windows(marker.len()).any(|w| w == marker.as_bytes()) {
            return true;
        }
    }
    false
}

fn group_goes(report: &SanitiseReport) {
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::OptionalContentGroup && r.object == Some(6)),
        "{report:?}"
    );
    assert_eq!(kept(report, KeptKind::LayerInUse), 0, "{:?}", report.hidden_kept);
}

#[test]
fn an_off_layer_in_a_tiling_pattern_goes() {
    let pattern = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 \
         /Resources << /Properties << /oc 6 0 R >> >>",
        "/OC /oc BDC 1 1 7 7 re f EMC 0 0 2 2 re f",
    );
    let mut doc = page(
        "/Pattern cs /P0 scn 0 0 100 100 re f",
        "/Pattern << /P0 7 0 R >>",
        OFF,
        "",
        &[GROUP, &pattern],
    );
    let report = strip(&mut doc);
    let cell = decoded(&doc, 7);
    assert!(!cell.contains("7 7 re") && cell.contains("0 0 2 2 re"), "{cell}");
    assert!(has(&report, RemovedKind::LayerContent, "path"), "{report:?}");
    group_goes(&report);
}

/// A page showing one glyph of a Type 3 font (object 7) whose procedure is object 8.
fn type3(font_resources: &str, page_resources: &str) -> Document {
    let font = format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 500 500] /FontMatrix [0.001 0 0 0.001 0 0] \
         /CharProcs << /a 8 0 R >> /Encoding << /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [500] \
         {font_resources} >>"
    );
    let glyph = stream(
        "",
        "500 0 0 0 500 500 d1 /OC /oc BDC 0 0 400 400 re f EMC 0 0 100 100 re f",
    );
    page(
        "BT /T3 24 Tf 100 400 Td (a) Tj ET",
        &format!("/Font << /T3 7 0 R >> {page_resources}"),
        OFF,
        "",
        &[GROUP, &font, &glyph],
    )
}

#[test]
fn an_off_layer_in_a_type3_glyph_procedure_goes() {
    let mut doc = type3("/Resources << /Properties << /oc 6 0 R >> >>", "");
    let report = strip(&mut doc);
    let glyph = decoded(&doc, 8);
    assert!(!glyph.contains("400 400 re"), "{glyph}");
    assert!(glyph.contains("d1") && glyph.contains("100 100 re"), "{glyph}");
    assert!(!written(&doc, 7).contains("/oc"), "{}", written(&doc, 7));
    group_goes(&report);
}

/// A font without resources draws with each page's, so its groups can't be told apart.
#[test]
fn a_glyph_procedure_without_resources_of_its_own_is_listed_as_undecided() {
    let mut doc = type3("", OC);
    let report = strip(&mut doc);
    assert!(decoded(&doc, 8).contains("400 400 re"));
    assert!(kept(&report, KeptKind::UndecidedLayer) > 0, "{:?}", report.hidden_kept);
    assert!(kept(&report, KeptKind::LayerInUse) > 0, "{:?}", report.hidden_kept);
}

/// A form (object 7) drawing `content` with `/F1` and the off group as `/oc`, on a page
/// drawing `page_content`.
fn form(page_content: &str, content: &str) -> Document {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] \
         /Resources << /Font << /F1 5 0 R >> /Properties << /oc 6 0 R >> >>",
        content,
    );
    page(page_content, "/XObject << /Fm 7 0 R >>", OFF, "", &[GROUP, &form])
}

const CLIP_TEXT: &str = "/OC /oc BDC BT /F1 12 Tf 72 700 Td (CLIPSHAPE) Tj ET EMC 0 0 612 792 re f";

#[test]
fn a_forms_text_that_clips_by_a_mode_set_before_it_stays() {
    for (page_content, source) in [
        ("/Fm Do", format!("7 Tr {CLIP_TEXT}")),
        ("q 7 Tr /Fm Do Q", CLIP_TEXT.to_owned()),
        // A mode written as a real number clips as well.
        ("/Fm Do", format!("7.0 Tr {CLIP_TEXT}")),
        ("q 7.0 Tr /Fm Do Q", CLIP_TEXT.to_owned()),
    ] {
        let mut doc = form(page_content, &source);
        let report = strip(&mut doc);
        assert!(decoded(&doc, 7).contains("(CLIPSHAPE)"), "{page_content}: {source}");
        assert!(kept(&report, KeptKind::NotRemovable) > 0, "{:?}", report.hidden_kept);
    }
}

#[test]
fn a_forms_text_goes_once_the_clipping_mode_is_restored_or_set_back() {
    for source in [
        format!("q 7 Tr Q {CLIP_TEXT}"),
        format!("0 Tr {CLIP_TEXT}"),
        CLIP_TEXT.to_owned(),
    ] {
        let mut doc = form("/Fm Do", &source);
        strip(&mut doc);
        assert!(!decoded(&doc, 7).contains("(CLIPSHAPE)"), "{source}");
    }
}

/// A text object that sets its own mode isn't taken to clip, whatever its caller set.
#[test]
fn a_forms_text_under_its_own_mode_goes_whatever_the_caller_set() {
    let source = "/OC /oc BDC BT 0 Tr /F1 12 Tf 72 700 Td (OWNMODE) Tj ET EMC";
    let mut doc = form("q 7 Tr /Fm Do Q", source);
    strip(&mut doc);
    assert!(!decoded(&doc, 7).contains("(OWNMODE)"), "{}", decoded(&doc, 7));
}

#[test]
fn a_form_whose_drawing_goes_takes_its_elements_replacement_text() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /StructParents 0 \
         /Resources << /Font << /F1 5 0 R >> >>",
        "/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (WHOLE) Tj ET EMC",
    );
    let mut doc = page(
        "/OC /oc BDC /Fm Do EMC",
        "/XObject << /Fm 7 0 R >> /Properties << /oc 6 0 R >>",
        &format!("{OFF} /StructTreeRoot 8 0 R"),
        "",
        &[
            GROUP,
            &form,
            "<< /Type /StructTreeRoot /K [10 0 R] /ParentTree 9 0 R /ParentTreeNextKey 1 >>",
            "<< /Nums [0 [10 0 R]] >>",
            "<< /Type /StructElem /S /P /P 8 0 R /ActualText (GONEFORMSECRET) /K << /Type /MCR /Stm 7 0 R /MCID 0 >> >>",
        ],
    );
    let report = strip(&mut doc);
    assert!(!leaks(&doc, "GONEFORMSECRET"), "{report:?}");
}

/// A form something still draws keeps its elements' text, which stands for what shows there.
#[test]
fn a_form_still_drawn_elsewhere_keeps_its_elements_replacement_text_and_is_listed() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /StructParents 0 \
         /Resources << /Font << /F1 5 0 R >> >>",
        "/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (TWICE) Tj ET EMC",
    );
    let mut doc = page(
        "/OC /oc BDC /Fm Do EMC /Fm Do",
        "/XObject << /Fm 7 0 R >> /Properties << /oc 6 0 R >>",
        &format!("{OFF} /StructTreeRoot 8 0 R"),
        "",
        &[
            GROUP,
            &form,
            "<< /Type /StructTreeRoot /K [10 0 R] /ParentTree 9 0 R /ParentTreeNextKey 1 >>",
            "<< /Nums [0 [10 0 R]] >>",
            "<< /Type /StructElem /S /P /P 8 0 R /ActualText (SHOWNTEXT) /K << /Type /MCR /Stm 7 0 R /MCID 0 >> >>",
        ],
    );
    let report = strip(&mut doc);
    assert!(leaks(&doc, "SHOWNTEXT"), "{report:?}");
    assert!(kept(&report, KeptKind::AlternateTextKept) > 0, "{report:?}");
}

/// Replacement text on the marked content around a form's drawing could stand in for what the
/// form lost, from the page or from a form between them.
#[test]
fn replacement_text_around_a_drawing_of_a_form_that_loses_content_goes() {
    let inner = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] \
         /Resources << /Font << /F1 5 0 R >> /Properties << /oc 6 0 R >> >>",
        "/OC /oc BDC BT /F1 12 Tf 72 700 Td (LAYER) Tj ET EMC",
    );
    let outer = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /In 7 0 R >> >>",
        "/Span <</ActualText (BETWEENSECRET)>> BDC /In Do EMC",
    );
    let mut doc = page(
        "/Span <</ActualText (AROUNDSECRET)>> BDC /Fm Do EMC",
        "/XObject << /Fm 8 0 R >>",
        OFF,
        "",
        &[GROUP, &inner, &outer],
    );
    let report = strip(&mut doc);
    assert!(content(&doc).contains("/Fm Do"), "{}", content(&doc));
    assert!(
        !leaks(&doc, "AROUNDSECRET") && !leaks(&doc, "BETWEENSECRET"),
        "{report:?}"
    );
}

#[test]
fn an_off_layer_in_a_direct_type3_fonts_glyph_goes() {
    let glyph = stream(
        "",
        "500 0 0 0 500 500 d1 /OC /oc BDC 0 0 400 400 re f EMC 0 0 100 100 re f",
    );
    let mut doc = page(
        "BT /T3 24 Tf 100 400 Td (a) Tj ET",
        "/Font << /T3 << /Type /Font /Subtype /Type3 /FontBBox [0 0 500 500] /FontMatrix [0.001 0 0 0.001 0 0] \
         /CharProcs << /a 7 0 R >> /Encoding << /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [500] \
         /Resources << /Properties << /oc 6 0 R >> >> >> >>",
        OFF,
        "",
        &[GROUP, &glyph],
    );
    strip(&mut doc);
    assert!(!decoded(&doc, 7).contains("400 400 re"), "{}", decoded(&doc, 7));
}

#[test]
fn a_forms_structure_elements_lose_their_replacement_text() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /StructParents 0 \
         /Resources << /Font << /F1 5 0 R >> /Properties << /oc 6 0 R >> >>",
        "/OC /oc BDC /P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (FORMLAYER) Tj ET EMC EMC",
    );
    let mut doc = page(
        "/Fm Do",
        "/XObject << /Fm 7 0 R >>",
        &format!("{OFF} /StructTreeRoot 8 0 R"),
        "",
        &[
            GROUP,
            &form,
            "<< /Type /StructTreeRoot /K [10 0 R] /ParentTree 9 0 R /ParentTreeNextKey 1 >>",
            "<< /Nums [0 [11 0 R]] >>",
            "<< /Type /StructElem /S /Div /P 8 0 R /K [11 0 R] /Alt (DIVSECRET) >>",
            "<< /Type /StructElem /S /P /P 10 0 R /ActualText (FORMSECRET) /K << /Type /MCR /Stm 7 0 R /MCID 0 >> >>",
        ],
    );
    let report = strip(&mut doc);
    for element in [10, 11] {
        assert!(
            report
                .hidden_content
                .iter()
                .any(|r| r.kind == RemovedKind::AlternateText && r.object == Some(element)),
            "{element}: {report:?}"
        );
    }
    assert_eq!(
        kept(&report, KeptKind::AlternateTextKept),
        0,
        "{:?}",
        report.hidden_kept
    );
    assert!(!leaks(&doc, "FORMSECRET") && !leaks(&doc, "DIVSECRET"));
}

const KEPT_AND_WHITE: &str = "BT /F1 12 Tf 72 700 Td 0 g (Kept) Tj ET BT /F1 12 Tf 72 600 Td 1 1 1 rg (white) Tj ET";

#[test]
fn a_named_property_list_loses_its_replacement_text_in_the_pages_resources() {
    for (properties, extra) in [
        ("/P1 << /ActualText (NAMEDSECRET) /Lang (en) >>", None),
        ("/P1 6 0 R", Some("<< /ActualText (NAMEDSECRET) /Lang (en) >>")),
    ] {
        let objects: Vec<&str> = extra.into_iter().collect();
        let mut doc = page(
            &format!("/Span /P1 BDC {KEPT_AND_WHITE} EMC"),
            &format!("/Properties << {properties} >>"),
            "",
            "",
            &objects,
        );
        let report = strip(&mut doc);
        assert!(content(&doc).contains("/P1 BDC"), "{}", content(&doc));
        assert!(has(&report, RemovedKind::AlternateText, "marked-content"), "{report:?}");
        assert_eq!(
            kept(&report, KeptKind::AlternateTextKept),
            0,
            "{:?}",
            report.hidden_kept
        );
        assert!(written(&doc, 3).contains("/Lang"), "{}", written(&doc, 3));
        assert!(!leaks(&doc, "NAMEDSECRET"), "{properties}");
    }
}

/// A list that content which loses nothing names too stays as it is, and is listed.
#[test]
fn a_named_property_list_other_content_names_stays_listed() {
    for other in [
        "/Span /P1 BDC BT /F1 12 Tf 72 500 Td 0 g (Other) Tj ET EMC",
        "/Mark /P1 DP",
    ] {
        let mut doc = page(
            &format!("/Span /P1 BDC {KEPT_AND_WHITE} EMC {other}"),
            "/Properties << /P1 << /ActualText (NAMEDSECRET) >> >>",
            "",
            "",
            &[],
        );
        let report = strip(&mut doc);
        assert!(kept(&report, KeptKind::AlternateTextKept) > 0, "{other}: {report:?}");
        assert!(leaks(&doc, "NAMEDSECRET"));
    }
}

/// Resources a page tree node shares keep the list as it was: cleared in the page's copy, and
/// listed since the file still holds it.
#[test]
fn a_named_property_list_that_shared_resources_still_hold_is_listed() {
    let source = stream("", &format!("/Span /P1 BDC {KEPT_AND_WHITE} EMC"));
    let other = stream("", "BT /F1 12 Tf 72 700 Td (Two) Tj ET");
    for list in ["<< /ActualText (NAMEDSECRET) >>", "9 0 R"] {
        let pages = format!(
            "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 \
             /Resources << /Font << /F1 5 0 R >> /Properties << /P1 {list} >> >> >>"
        );
        let mut doc = Document::open(
            classic_with_root(
                &[
                    "<< /Type /Catalog /Pages 2 0 R >>",
                    &pages,
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>",
                    &source,
                    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 7 0 R >>",
                    &other,
                    "<< /Padding true >>",
                    "<< /ActualText (NAMEDSECRET) >>",
                ],
                "",
            ),
            laminapdf_cos::OpenOptions::default(),
        )
        .unwrap();
        let report = strip(&mut doc);
        assert!(!written(&doc, 3).contains("NAMEDSECRET"), "{}", written(&doc, 3));
        assert!(kept(&report, KeptKind::AlternateTextKept) > 0, "{list}: {report:?}");
        assert!(leaks(&doc, "NAMEDSECRET"));
    }
}
