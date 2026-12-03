//! Annotations that lie wholly outside the page (#923): they go as those on off layers do, with
//! their popups; widgets and unapplied redactions stay and are listed, and `reveal`'s scan
//! counts them.

use laminapdf_ops::{Document, KeptKind, RemovedKind, SanitiseReport};

use super::{kept, page, strip};

const OUTSIDE: &str = "[700 100 800 120]";
const ON: &str = "[100 100 200 120]";

fn annot(subtype: &str, rect: &str, more: &str) -> String {
    format!("<< /Type /Annot /Subtype /{subtype} /Rect {rect} {more} >>")
}

/// A page whose `/Annots` are `annots`, objects 6 on.
fn annotated(annots: &[String]) -> Document {
    let list: Vec<String> = (0..annots.len()).map(|i| format!("{} 0 R", 6 + i)).collect();
    let objects: Vec<&str> = annots.iter().map(String::as_str).collect();
    page("", "", "", &list.join(" "), &objects)
}

fn removed(report: &SanitiseReport) -> Vec<u32> {
    let mut out: Vec<u32> = report
        .hidden_content
        .iter()
        .filter(|r| r.kind == RemovedKind::Annotation)
        .filter_map(|r| r.object)
        .collect();
    out.sort_unstable();
    out
}

fn counted(doc: &Document) -> Vec<(usize, u32)> {
    doc.disclosure().unwrap().off_page_annotations()
}

#[test]
fn an_annotation_off_the_page_goes_with_its_popup_and_one_on_it_stays_with_its_own() {
    let mut doc = annotated(&[
        annot("Square", OUTSIDE, "/Popup 7 0 R"),
        // The popup's window is on the page: it follows its parent.
        annot("Popup", ON, "/Parent 6 0 R"),
        annot("Square", ON, "/Popup 9 0 R"),
        // A window beside the page, as viewers place them: it follows its parent too.
        annot("Popup", OUTSIDE, "/Parent 8 0 R"),
        annot("Link", "[-200 -200 -100 -100]", ""),
        // Without a parent, a popup is judged where it sits.
        annot("Popup", OUTSIDE, "/Contents (note)"),
    ]);
    assert_eq!(counted(&doc), [(0, 3)]);
    let report = strip(&mut doc);
    assert_eq!(removed(&report), [6, 7, 10, 11]);
    assert_eq!(counted(&doc), []);
    assert_eq!(doc.disclosure().unwrap().annotations.len(), 2);
}

#[test]
fn widgets_and_unapplied_redactions_off_the_page_stay_and_are_listed() {
    let mut doc = annotated(&[annot("Widget", OUTSIDE, "/FT /Tx /T (a)"), annot("Redact", OUTSIDE, "")]);
    assert_eq!(counted(&doc), [(0, 2)]);
    let report = strip(&mut doc);
    assert_eq!(removed(&report), [] as [u32; 0]);
    assert_eq!(kept(&report, KeptKind::FormField), 1);
    assert_eq!(kept(&report, KeptKind::RedactionMark), 1);
    assert_eq!(counted(&doc), [(0, 2)]);
}

#[test]
fn what_meets_the_page_or_marks_its_corner_stays() {
    let mut doc = annotated(&[
        annot("Square", "[-10 100 10 120]", ""),
        annot("Link", "[0 0 0 0]", ""),
        // Wholly past an edge it doesn't touch the page, though it has no area.
        annot("Square", "[-50 -50 -50 -50]", ""),
    ]);
    let report = strip(&mut doc);
    assert_eq!(removed(&report), [8]);
}

/// A note's icon is drawn upright from its upper-left corner at a size of the viewer's own.
#[test]
fn a_note_just_off_the_page_that_may_be_drawn_onto_it_stays_and_is_listed() {
    let mut doc = annotated(&[
        annot("Text", "[-5 700 0 720]", ""),
        annot("Text", "[-80 700 -60 720]", ""),
    ]);
    assert_eq!(counted(&doc), [(0, 1)]);
    let report = strip(&mut doc);
    assert_eq!(removed(&report), [7]);
    assert_eq!(kept(&report, KeptKind::NearPageEdge), 1);
}

#[test]
fn an_annotation_two_pages_list_stays_when_one_of_them_shows_it() {
    let all = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [5 0 R] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1000 792] /Annots [5 0 R] >>",
        "<< /Type /Annot /Subtype /Square /Rect [700 100 800 120] >>",
    ];
    let mut doc = Document::open(
        laminapdf_test_fixtures::classic_with_root(&all, ""),
        laminapdf_model::OpenOptions::default(),
    )
    .unwrap();
    assert_eq!(counted(&doc), []);
    assert_eq!(removed(&strip(&mut doc)), [] as [u32; 0]);
}

/// A viewer draws markup that has no appearance from its quadrilaterals, wherever `/Rect` is.
#[test]
fn markup_without_an_appearance_whose_points_reach_the_page_stays() {
    let quads = "/QuadPoints [100 120 200 120 100 100 200 100]";
    // An `/AP` without a normal appearance leaves the viewer to draw one too.
    let empty = format!("{quads} /AP << >>");
    let mut doc = annotated(&[annot("Highlight", OUTSIDE, quads), annot("Highlight", OUTSIDE, &empty)]);
    assert_eq!(counted(&doc), []);
    let report = strip(&mut doc);
    assert_eq!(removed(&report), [] as [u32; 0]);
    assert_eq!(kept(&report, KeptKind::NearPageEdge), 2);
}
