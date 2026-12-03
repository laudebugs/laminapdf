//! `StripHiddenContent` (E11h): off layers, content off the page and hidden text go, text stays
//! text and keeps its place, invisible text stays, and what can't be decided stays and is listed.

use laminapdf_model::OpenOptions;
use laminapdf_ops::{
    Document, KeptKind, Op, Origin, RemovedKind, Sanitise, SanitiseReport, SanitiseWarning, StripHiddenContent,
};
use laminapdf_test_fixtures::{classic_with_root, stream_body};
use laminapdf_text::TextExtractor;

use super::{file, sanitise, snapshot};

mod off_page;
mod places;
mod review1;
mod review2;
mod review3;
mod review4;
mod shared_forms;

const HIDDEN: &str = "SENTINEL-HIDDEN-7f3a";

/// Each page's text lines.
pub(super) fn lines(doc: &Document) -> Vec<Vec<String>> {
    let pages = doc.pages().unwrap();
    let mut extractor = TextExtractor::new();
    pages.iter().map(|p| extractor.page(doc, &p).unwrap().lines()).collect()
}

/// Each glyph's text and origin on page 0.
fn glyphs(doc: &Document) -> Vec<(String, f64, f64)> {
    glyphs_on(doc, 0)
}

/// Each glyph's text and origin on page `index`.
pub(super) fn glyphs_on(doc: &Document, index: usize) -> Vec<(String, f64, f64)> {
    let pages = doc.pages().unwrap();
    let text = TextExtractor::new().page(doc, &pages.get(index).unwrap()).unwrap();
    text.glyphs
        .iter()
        .map(|g| (g.text.clone(), g.origin.x, g.origin.y))
        .collect()
}

/// A one-page document drawing `content`, with Helvetica as `/F1`, more `/Resources` entries
/// `resources`, more catalog entries `catalog`, `/Annots` `annots`, and objects from 6 on.
pub(super) fn page(content: &str, resources: &str, catalog: &str, annots: &str, objects: &[&str]) -> Document {
    let stream = String::from_utf8(stream_body("", content.as_bytes())).unwrap();
    let catalog = format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>");
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [{annots}] \
         /Resources << /Font << /F1 5 0 R >> {resources} >> >>"
    );
    let mut all = vec![
        catalog.as_str(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        page.as_str(),
        stream.as_str(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ];
    all.extend_from_slice(objects);
    Document::open(classic_with_root(&all, ""), OpenOptions::default()).unwrap()
}

/// The catalog entry for one group, object 6, that the default configuration turns off.
pub(super) const OFF: &str = "/OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >>";
pub(super) const GROUP: &str = "<< /Type /OCG /Name (Draft) >>";

pub(super) fn strip(doc: &mut Document) -> SanitiseReport {
    sanitise(doc, StripHiddenContent::new())
}

pub(super) fn has(report: &SanitiseReport, kind: RemovedKind, subtype: &str) -> bool {
    report
        .hidden_content
        .iter()
        .any(|r| r.kind == kind && r.subtype.as_deref() == Some(subtype))
}

pub(super) fn kept(report: &SanitiseReport, kind: KeptKind) -> u32 {
    report
        .hidden_kept
        .iter()
        .filter(|k| k.kind == kind)
        .map(|k| k.count)
        .sum()
}

#[test]
fn off_layers_off_page_and_hidden_text_go_and_the_ocr_layer_stays() {
    let mut doc = file("only-hidden.pdf");
    let before = lines(&doc);
    let report = strip(&mut doc);
    for (kind, subtype) in [
        (RemovedKind::LayerContent, "text"),
        (RemovedKind::LayerContent, "image"),
        (RemovedKind::OffPageContent, "text"),
        (RemovedKind::HiddenText, "low-contrast"),
        (RemovedKind::HiddenText, "tiny"),
        (RemovedKind::HiddenText, "covered"),
    ] {
        assert!(
            has(&report, kind, subtype),
            "{kind:?} {subtype}: {:?}",
            report.hidden_content
        );
    }
    // The image is named, and the run inside the shared form by the form.
    assert!(report.hidden_content.iter().any(|r| r.object == Some(71)));
    assert!(report.hidden_content.iter().any(|r| r.holder == Some(72)));
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::OptionalContentGroup && r.object == Some(70))
    );
    assert_eq!(kept(&report, KeptKind::InvisibleText), 1);
    // Text extraction reads the same but for the removed runs, on both pages.
    let want: Vec<Vec<String>> = before
        .iter()
        .map(|page| page.iter().filter(|l| !l.contains(HIDDEN)).cloned().collect())
        .collect();
    assert_eq!(lines(&doc), want);
    assert!(want.iter().all(|page| page.iter().any(|l| l == "shared form text")));
    assert!(want.first().unwrap().iter().any(|l| l == "LAMINA-OCR-7f3a"));
    let d = doc.disclosure().unwrap();
    assert!(d.layers_off.is_empty() && doc.catalog().unwrap().get("OCProperties").is_none());
    // The image is no longer one of the page's resources, so the rewrite leaves it out.
    let pages = doc.pages().unwrap();
    let resources = pages.get(0).unwrap().resources().unwrap().clone();
    let xobjects = doc.deref(resources.get("XObject").unwrap()).unwrap();
    assert!(xobjects.as_dict().unwrap().get("Im1").is_none());
}

#[test]
fn undo_puts_the_content_back_and_redo_removes_it_again() {
    let mut doc = file("only-hidden.pdf");
    let before = snapshot(&doc);
    strip(&mut doc);
    let after = snapshot(&doc);
    doc.undo().unwrap();
    assert_eq!((snapshot(&doc), doc.overlay().is_empty()), (before, true));
    doc.redo().unwrap();
    assert_eq!(snapshot(&doc), after);
}

#[test]
fn a_second_run_finds_nothing_more() {
    let mut doc = file("only-hidden.pdf");
    strip(&mut doc);
    let again = strip(&mut doc);
    assert!(again.hidden_content.is_empty(), "{:?}", again.hidden_content);
}

#[test]
fn sanitise_all_removes_hidden_content_and_says_nothing_stayed_unlooked() {
    let mut doc = file("hidden-everything.pdf");
    let report = sanitise(&mut doc, Sanitise::all());
    assert!(has(&report, RemovedKind::HiddenText, "covered"));
    assert!(!report.warnings.contains(&SanitiseWarning::HiddenContentKept));
    assert_eq!(kept(&report, KeptKind::InvisibleText), 1);
}

#[test]
fn a_white_run_between_two_black_ones_goes_and_the_one_after_stays_in_place() {
    let mut doc = page(
        "BT /F1 12 Tf 72 700 Td (Left ) Tj 1 1 1 rg (secret) Tj 0 g ( Right) Tj ET",
        "",
        "",
        "",
        &[],
    );
    let before = glyphs(&doc);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "low-contrast"));
    let after = glyphs(&doc);
    // "Left " is glyphs 0 to 4, "secret" 5 to 10, " Right" 11 on.
    let kept: Vec<_> = before
        .iter()
        .enumerate()
        .filter(|(i, _)| !(5..11).contains(i))
        .map(|(_, g)| g.clone())
        .collect();
    assert_eq!(after.iter().map(|g| g.0.as_str()).collect::<String>(), "Left  Right");
    // Every glyph that stays is where it was.
    assert_eq!(after.len(), kept.len());
    for (a, k) in after.iter().zip(&kept) {
        assert!(
            a.0 == k.0 && (a.1 - k.1).abs() < 1e-6 && (a.2 - k.2).abs() < 1e-6,
            "{a:?} was {k:?}"
        );
    }
}

#[test]
fn covered_words_inside_one_show_go_and_the_rest_of_the_line_keeps_its_place() {
    let mut doc = page(
        "BT /F1 12 Tf 72 700 Td (Pay John Smith now.) Tj ET 95 694 62 16 re f",
        "",
        "",
        "",
        &[],
    );
    let before = glyphs(&doc);
    let report = strip(&mut doc);
    assert!(has(&report, RemovedKind::HiddenText, "covered"));
    let after = glyphs(&doc);
    assert_eq!(after.iter().map(|g| g.0.as_str()).collect::<String>(), "Pay   now.");
    let now = |gs: &[(String, f64, f64)]| gs.iter().rev().take(4).map(|g| g.1).collect::<Vec<_>>();
    assert_eq!(now(&after), now(&before));
}

#[test]
fn an_undecided_membership_keeps_its_content_and_its_group() {
    let mut doc = page(
        "/OC /m BDC BT /F1 12 Tf 72 700 Td (maybe) Tj ET 10 10 20 20 re f EMC",
        "/Properties << /m 7 0 R >>",
        OFF,
        "",
        &[GROUP, "<< /Type /OCMD /OCGs [6 0 R] /P /SomeOn >>"],
    );
    let report = strip(&mut doc);
    assert_eq!(lines(&doc), [vec!["maybe".to_owned()]]);
    let content = doc.page_content(doc.pages().unwrap().get(0).unwrap().cos()).unwrap();
    assert!(String::from_utf8_lossy(&content).contains("10 10 20 20 re f"));
    assert_eq!(kept(&report, KeptKind::UndecidedLayer), 2);
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::LayerInUse && k.object == Some(6))
    );
    assert!(doc.catalog().unwrap().get("OCProperties").is_some());
}

#[test]
fn a_name_the_resources_lack_is_undecided_and_stays() {
    let mut doc = page(
        "/OC /nowhere BDC BT /F1 12 Tf 72 700 Td (stays) Tj ET EMC",
        "",
        OFF,
        "",
        &[GROUP],
    );
    let report = strip(&mut doc);
    assert_eq!(lines(&doc), [vec!["stays".to_owned()]]);
    assert_eq!(kept(&report, KeptKind::UndecidedLayer), 1);
}

#[test]
fn a_visibility_expression_that_hides_takes_its_content() {
    let mut doc = page(
        "/OC /m BDC BT /F1 12 Tf 72 700 Td (gone) Tj ET EMC BT /F1 12 Tf 72 600 Td (kept) Tj ET",
        "/Properties << /m 7 0 R >>",
        OFF,
        "",
        &[GROUP, "<< /Type /OCMD /VE [/And 6 0 R] /OCGs [6 0 R] /P /AllOff >>"],
    );
    strip(&mut doc);
    assert_eq!(lines(&doc), [vec!["kept".to_owned()]]);
}

#[test]
fn an_xobject_whose_own_group_is_off_is_not_drawn_any_more() {
    let image = String::from_utf8(stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /OC 6 0 R",
        b"\x40",
    ))
    .unwrap();
    let mut doc = page(
        "q 10 0 0 10 100 100 cm /Im1 Do Q",
        "/XObject << /Im1 7 0 R >>",
        OFF,
        "",
        &[GROUP, &image],
    );
    let report = strip(&mut doc);
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::LayerContent && r.object == Some(7))
    );
    assert_eq!(doc.disclosure().unwrap().layers_off, Vec::<String>::new());
}

#[test]
fn an_annotation_in_an_off_layer_goes_and_a_widget_stays() {
    let mut doc = page(
        "",
        "",
        &format!("{OFF} /AcroForm << /Fields [8 0 R] >>"),
        "7 0 R 8 0 R",
        &[
            GROUP,
            "<< /Type /Annot /Subtype /Square /Rect [10 10 50 50] /OC 6 0 R >>",
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) /Rect [10 60 50 80] /OC 6 0 R >>",
        ],
    );
    let report = strip(&mut doc);
    assert!(
        report
            .hidden_content
            .iter()
            .any(|r| r.kind == RemovedKind::Annotation && r.object == Some(7))
    );
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::FormField && k.object == Some(8))
    );
    // The widget still names the group, which stays off.
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::LayerInUse && k.object == Some(6))
    );
}

#[test]
fn objects_wholly_off_the_page_go_and_one_across_its_edge_stays() {
    let mut doc = page(
        "0 0 1 rg -100 100 50 50 re f 600 100 50 50 re f BT /F1 12 Tf 72 900 Td (above) Tj ET",
        "",
        "",
        "",
        &[],
    );
    let report = strip(&mut doc);
    let off = report
        .hidden_content
        .iter()
        .filter(|r| r.kind == RemovedKind::OffPageContent)
        .count();
    assert_eq!(off, 2, "{:?}", report.hidden_content);
    assert!(lines(&doc).iter().all(Vec::is_empty));
}

#[test]
fn a_clipping_path_off_the_page_stays() {
    let mut doc = page(
        "q -100 -100 10 10 re W n BT /F1 12 Tf 72 700 Td (clipped) Tj ET Q",
        "",
        "",
        "",
        &[],
    );
    strip(&mut doc);
    let content = doc.page_content(doc.pages().unwrap().get(0).unwrap().cos()).unwrap();
    assert!(String::from_utf8_lossy(&content).contains("re W n"));
}

#[test]
fn the_wire_form_takes_no_arguments() {
    let op: Op = serde_json::from_str(r#"{"op":"stripHiddenContent","args":{}}"#).unwrap();
    assert_eq!(op, StripHiddenContent::new().into());
    assert!(op.requires_rewrite());
    let mut doc = file("only-hidden.pdf");
    let applied = doc.apply_all(Origin::Local, [op]).unwrap();
    assert!(applied.sanitised.is_some());
}

/// A clip inside an off layer stays (it changes what follows), and so does the layer around it,
/// which still names the group: the clip goes on clipping only where the layer would.
#[test]
fn a_clip_inside_an_off_layer_keeps_the_layer_around_it() {
    let mut doc = page(
        "/OC /oc BDC 0 0 100 100 re W n BT /F1 12 Tf 72 700 Td (gone) Tj ET EMC",
        "/Properties << /oc 6 0 R >>",
        OFF,
        "",
        &[GROUP],
    );
    let report = strip(&mut doc);
    let content = doc.page_content(doc.pages().unwrap().get(0).unwrap().cos()).unwrap();
    let content = String::from_utf8_lossy(&content);
    assert!(
        content.contains("/OC /oc BDC") && content.contains("re W n"),
        "{content}"
    );
    assert!(lines(&doc).iter().all(Vec::is_empty));
    assert!(
        report
            .hidden_kept
            .iter()
            .any(|k| k.kind == KeptKind::LayerInUse && k.object == Some(6))
    );
}
