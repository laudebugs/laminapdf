//! Review round 1 of E11h: what the first version let through or removed wrongly.

use laminapdf_ops::{KeptKind, RemovedKind, Sanitise, SanitiseCategory, StripHiddenContent};

use super::super::sanitise;
use super::{GROUP, OFF, has, kept, lines, page, strip};

/// The page's content, decoded, as one string.
fn content(doc: &laminapdf_ops::Document) -> String {
    let pages = doc.pages().unwrap();
    String::from_utf8_lossy(&doc.page_content(pages.get(0).unwrap().cos()).unwrap()).into_owned()
}

/// Every object of the document as written, and every stream decoded.
fn everything(doc: &laminapdf_ops::Document) -> String {
    let mut out = String::new();
    let numbers: Vec<u32> = doc.object_numbers().collect();
    for num in numbers {
        let Ok(object) = doc.object(num) else { continue };
        out.push_str(&String::from_utf8_lossy(&object.to_bytes()));
        if let laminapdf_cos::Object::Stream(s) = &*object
            && let Ok(data) = doc.cos().decode_stream(s)
        {
            out.push_str(&String::from_utf8_lossy(&data));
        }
    }
    out
}

const OC: &str = "/Properties << /oc 6 0 R >>";

/// S1: a show outside any text object, inside an off layer, goes with the layer.
#[test]
fn a_stray_show_inside_an_off_layer_goes() {
    let mut doc = page("/OC /oc BDC /F1 12 Tf (STRAYSECRET) Tj EMC", OC, OFF, "", &[GROUP]);
    strip(&mut doc);
    assert!(!content(&doc).contains("STRAYSECRET"), "{}", content(&doc));
}

/// S1: a path whose painting operator is inside an off layer isn't painted after the strip.
#[test]
fn a_path_painted_inside_an_off_layer_is_not_painted_after() {
    let mut doc = page("100 100 200 200 re /OC /oc BDC f EMC", OC, OFF, "", &[GROUP]);
    strip(&mut doc);
    let after = content(&doc);
    // Either the path went, or the layer still hides its painting.
    assert!(!after.contains(" f") || after.contains("/OC /oc BDC"), "{after}");
}

/// S1: a nested sequence inside an off layer, holding a stray show, goes whole.
#[test]
fn a_nested_sequence_inside_an_off_layer_goes_whole() {
    let mut doc = page(
        "/OC /oc BDC /P <</MCID 0>> BDC (NESTEDSECRET) Tj EMC EMC",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    strip(&mut doc);
    assert!(!content(&doc).contains("NESTEDSECRET"), "{}", content(&doc));
}

/// S2: a sequence whose glyphs all go takes its property list with it.
#[test]
fn a_sequence_whose_glyphs_all_go_takes_its_actual_text() {
    let mut doc = page(
        "BT /F1 12 Tf 72 700 Td (Visible ) Tj /Span <</ActualText (ACTUALSECRET)>> BDC 1 1 1 rg (white) Tj EMC ET",
        "",
        "",
        "",
        &[],
    );
    strip(&mut doc);
    let after = content(&doc);
    assert!(!after.contains("ACTUALSECRET"), "{after}");
    assert_eq!(lines(&doc), [vec!["Visible".to_owned()]]);
}

/// S2: a marked point inside an off layer goes with its property list.
#[test]
fn a_marked_point_inside_an_off_layer_goes() {
    let mut doc = page(
        "/OC /oc BDC /Note <</X (DPSECRET)>> DP BT /F1 12 Tf 72 700 Td (gone) Tj ET EMC",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    strip(&mut doc);
    assert!(!content(&doc).contains("DPSECRET"), "{}", content(&doc));
}

/// S2: a structure element whose MCID loses some of its glyphs loses its replacement text, which
/// could carry them, and the report names it.
#[test]
fn a_structure_element_that_loses_text_loses_its_actual_text() {
    let stream = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "",
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td 0 g (Kept ) Tj 1 1 1 rg (white) Tj ET EMC",
    ))
    .unwrap();
    let mut doc = laminapdf_ops::Document::open(
        laminapdf_test_fixtures::classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 6 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /StructParents 0 \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
                &stream,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
                "<< /Type /StructTreeRoot /K [8 0 R] /ParentTree 7 0 R /ParentTreeNextKey 1 >>",
                "<< /Nums [0 [8 0 R]] >>",
                "<< /Type /StructElem /S /P /P 6 0 R /Pg 3 0 R /K 0 /ActualText (ELEMSECRET) /Alt (ALTSECRET) >>",
            ],
            "",
        ),
        laminapdf_cos::OpenOptions::default(),
    )
    .unwrap();
    let report = strip(&mut doc);
    let element = String::from_utf8_lossy(&doc.object(8).unwrap().to_bytes()).into_owned();
    assert!(
        !element.contains("ELEMSECRET") && !element.contains("ALTSECRET"),
        "{element}"
    );
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::AlternateText && r.object == Some(8))
    );
}

/// S3: text under a comment's appearance, or under an unapplied redaction, isn't hidden content
/// the strip removes: it stays, and the report lists it.
#[test]
fn text_under_an_annotation_stays_and_is_listed() {
    let appearance = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 200 30]",
        b"0 g 0 0 200 30 re f",
    ))
    .unwrap();
    for subtype in ["Square", "Redact"] {
        let mut doc = page(
            "BT /F1 12 Tf 72 700 Td (UNDERNOTE) Tj ET",
            "",
            "",
            "7 0 R",
            &[
                "<< /Type /Foo >>",
                &format!("<< /Type /Annot /Subtype /{subtype} /Rect [60 690 260 720] /AP << /N 8 0 R >> >>"),
                &appearance,
            ],
        );
        let report = strip(&mut doc);
        assert_eq!(lines(&doc), [vec!["UNDERNOTE".to_owned()]], "{subtype}");
        assert!(
            kept(&report, KeptKind::CoveredByAnnotation) > 0,
            "{subtype}: {:?}",
            report.hidden_kept
        );
    }
}

/// S4: a group a usage application can turn on (here for viewing) is undecided: its content
/// stays and is listed.
#[test]
fn a_group_a_usage_application_names_is_undecided() {
    let mut doc = page(
        "/OC /oc BDC BT /F1 12 Tf 72 700 Td (WATERMARK) Tj ET EMC",
        OC,
        "/OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] /AS [<< /Event /View /OCGs [6 0 R] /Category [/View] >>] >> >>",
        "",
        &["<< /Type /OCG /Name (Watermark) /Usage << /View << /ViewState /ON >> >> >>"],
    );
    let report = strip(&mut doc);
    assert_eq!(lines(&doc), [vec!["WATERMARK".to_owned()]]);
    assert!(kept(&report, KeptKind::UndecidedLayer) > 0);
}

/// S5: white text over a black box inside an off layer is low-contrast once the layer goes: the
/// strip takes both, and the check after it agrees.
#[test]
fn white_text_on_a_box_in_an_off_layer_goes_with_the_box() {
    let mut doc = page(
        "/OC /oc BDC 0 g 0 0 612 792 re f EMC BT 1 1 1 rg /F1 12 Tf 72 700 Td (WHITEONBLACK) Tj ET",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    let report = sanitise(&mut doc, Sanitise::new(vec![SanitiseCategory::HiddenContent]));
    assert!(has(&report, RemovedKind::HiddenText, "low-contrast"));
    assert!(lines(&doc).iter().all(Vec::is_empty));
}

/// S6: a stroke whose width reaches onto the page, and a tall glyph whose top does, stay; text
/// well off the page goes.
#[test]
fn ink_that_reaches_onto_the_page_stays() {
    let mut doc = page(
        "q 100 0 0 1 0 0 cm 20 w -2 100 m -2 300 l S Q \
         BT /F1 100 Tf 72 -86 Td (\\305) Tj ET \
         BT /F1 12 Tf 72 -300 Td (FAROFF) Tj ET",
        "",
        "",
        "",
        &[],
    );
    strip(&mut doc);
    let after = content(&doc);
    assert!(after.contains("-2 100 m") && after.contains("(\\305)"), "{after}");
    assert!(!after.contains("FAROFF"), "{after}");
}

/// S7: a form's resources aren't pruned when a form it draws borrows them.
#[test]
fn a_form_whose_resources_another_form_borrows_keeps_them() {
    let image = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
        b"\x40",
    ))
    .unwrap();
    let outer = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /Im 8 0 R /Fb 9 0 R >> /Properties << /oc 6 0 R >> >>",
        b"/OC /oc BDC /Im Do EMC /Fb Do",
    ))
    .unwrap();
    let inner = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 612 792]",
        b"q 100 0 0 100 100 100 cm /Im Do Q",
    ))
    .unwrap();
    let mut doc = page(
        "/Fa Do",
        "/XObject << /Fa 7 0 R >>",
        OFF,
        "",
        &[GROUP, &outer, &image, &inner],
    );
    strip(&mut doc);
    let form = everything(&doc);
    assert!(form.contains("/Im 8 0 R"), "the inner form still finds its image");
}

/// S8: an annotation whose appearance is wholly in an off layer goes.
#[test]
fn an_annotation_whose_appearance_is_in_an_off_layer_goes() {
    let appearance = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 20] /OC 6 0 R",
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
            "<< /Type /Annot /Subtype /FreeText /Rect [10 10 110 30] /Contents (ANNOTSECRET) /DA (/Helv 12 Tf) /AP << /N 8 0 R >> >>",
            &appearance,
        ],
    );
    let report = strip(&mut doc);
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::Annotation && r.object == Some(7))
    );
}

/// D2: an unapplied redaction in an off layer stays: it is only listed.
#[test]
fn a_redaction_mark_in_an_off_layer_stays() {
    let mut doc = page(
        "",
        "",
        OFF,
        "7 0 R",
        &[
            GROUP,
            "<< /Type /Annot /Subtype /Redact /Rect [10 10 50 50] /OC 6 0 R >>",
        ],
    );
    let report = strip(&mut doc);
    assert!(!report.hidden_content.iter().any(|r| r.kind == RemovedKind::Annotation));
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::RedactionMark && k.object == Some(7))
    );
}

/// D3: invisible text inside an off layer or wholly off the page goes, and isn't listed as kept.
#[test]
fn invisible_text_in_an_off_layer_or_off_the_page_goes_and_is_not_listed() {
    let mut doc = page(
        "/OC /oc BDC BT 3 Tr /F1 12 Tf 72 700 Td (OCRLAYER) Tj ET EMC BT 3 Tr /F1 12 Tf 72 -300 Td (OCROFF) Tj ET",
        OC,
        OFF,
        "",
        &[GROUP],
    );
    let report = strip(&mut doc);
    assert!(lines(&doc).iter().all(Vec::is_empty));
    assert_eq!(kept(&report, KeptKind::InvisibleText), 0, "{:?}", report.hidden_kept);
}

/// S12: white text drawn with a blend mode that shows it dark isn't low contrast: it stays, and
/// the report lists it.
#[test]
fn white_text_under_a_blend_mode_stays_and_is_listed() {
    let mut doc = page(
        "/G0 gs BT 1 1 1 rg /F1 12 Tf 72 700 Td (BLENDED) Tj ET",
        "/ExtGState << /G0 << /BM /Difference >> >>",
        "",
        "",
        &[],
    );
    let report = strip(&mut doc);
    assert_eq!(lines(&doc), [vec!["BLENDED".to_owned()]]);
    assert!(kept(&report, KeptKind::BlendedText) > 0, "{:?}", report.hidden_kept);
}

/// S11: a strip and a sanitise in one transaction list what they kept once.
#[test]
fn kept_items_are_listed_once_across_two_ops() {
    let mut doc = super::super::file("only-hidden.pdf");
    let applied = doc
        .apply_all(
            laminapdf_ops::Origin::Local,
            [StripHiddenContent::new().into(), Sanitise::all().into()],
        )
        .unwrap();
    let report = applied.sanitised.unwrap();
    assert_eq!(kept(&report, KeptKind::InvisibleText), 1, "{:?}", report.hidden_kept);
}
