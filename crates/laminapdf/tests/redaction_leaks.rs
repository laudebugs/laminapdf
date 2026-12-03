//! A redaction mark never repeats the text under it (E12 plan §2, §5): not in the comment
//! threads (their `quoted` text), the Markdown, XFDF or FDF export, or the comment summary's
//! list, all of which read comments. The Review list (`redaction_marks`) is the one place that
//! shows it, from the session's own document.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

use laminapdf::{
    CommentFormat, Document, ExportCommentsOptions, ImportCommentsOptions, ImportMode, Op, OpenOptions, RectPt,
};
use laminapdf_test_fixtures::fixture;

const MARKER: &str = "SECRET-text-1";

/// `fixtures/redaction/text-line.pdf` with a text mark over its first line and an area mark
/// over it too.
fn marked() -> Document {
    let mut doc = Document::open_bytes(fixture("redaction/text-line.pdf"), OpenOptions::new()).unwrap();
    let line = RectPt::from_points(60.0, 80.0, 300.0, 16.0);
    let text = doc.mark_redaction(0, &[line]).unwrap();
    let area = doc.mark_redaction_area(0, line).unwrap();
    doc.apply(vec![Op::from(text), Op::from(area)]).unwrap();
    assert!(doc.redaction_marks().unwrap()[0].text.contains(MARKER));
    doc
}

#[test]
fn the_comment_threads_leave_marks_out() {
    let threads = marked().comment_threads(None).unwrap();
    assert_eq!(threads.len(), 0, "{threads:?}");
}

#[test]
fn no_comment_export_holds_the_marked_text() {
    let doc = marked();
    for format in [CommentFormat::Markdown, CommentFormat::Xfdf, CommentFormat::Fdf] {
        let bytes = doc.export_annotations(&ExportCommentsOptions::new(format)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(MARKER), "{format:?}: {text}");
    }
}

/// Comment import makes no marks (the file's marks are skipped), and Replace never deletes a
/// mark here, even when a comment in the file carries the mark's name.
#[test]
fn comment_import_makes_no_mark_and_replace_never_deletes_one() {
    let doc = marked();
    let xfdf = doc
        .export_annotations(&ExportCommentsOptions::new(CommentFormat::Xfdf))
        .unwrap();
    let mut fresh = Document::open_bytes(fixture("redaction/text-line.pdf"), OpenOptions::new()).unwrap();
    fresh
        .import_annotations(&xfdf, &ImportCommentsOptions::new(ImportMode::Add))
        .unwrap();
    assert_eq!(fresh.redaction_marks().unwrap().len(), 0);

    let mut again = marked();
    let before: Vec<_> = again.redaction_marks().unwrap().into_iter().map(|m| m.id).collect();
    let squares: Vec<String> = before
        .iter()
        .map(|id| format!(r##"<square page="0" name="{id}" rect="10,10,20,20" color="#FF0000"/>"##))
        .collect();
    let squares = squares.concat();
    let file = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve"><annots>{squares}</annots></xfdf>"#
    );
    again
        .import_annotations(file.as_bytes(), &ImportCommentsOptions::new(ImportMode::Replace))
        .unwrap();
    let after: Vec<_> = again.redaction_marks().unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(after, before);
}

/// A file's reply to a mark, matched by the mark's name, isn't made: a mark holds no text and
/// takes review states only. The import goes on and reports it skipped.
#[test]
fn a_files_reply_to_a_mark_is_left_out() {
    let mut doc = marked();
    let mark = doc.redaction_marks().unwrap()[0].id.to_string();
    let file = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve"><annots><text page="0" name="r1" inreplyto="{mark}" rect="10,10,30,30"><contents>John Smith</contents></text></annots></xfdf>"#
    );
    let (summary, _) = doc
        .import_annotations(file.as_bytes(), &ImportCommentsOptions::new(ImportMode::Merge))
        .unwrap();
    let replies = doc
        .page_annotations(0)
        .unwrap()
        .into_iter()
        .filter(|a| a.in_reply_to.as_deref() == Some(mark.as_str()))
        .count();
    assert_eq!((replies, summary.added), (0, 0), "{summary:?}");
}

/// A page with a note `a`, a mark `m` and a square `c`, tied as `ties` (m's and c's `/IRT`
/// and `/RT`).
fn tied(m: &str, c: &str) -> Document {
    let content = laminapdf_test_fixtures::stream_body("", b"BT /F1 12 Tf 100 700 Td (SECRET) Tj ET");
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [5 0 R 6 0 R 7 0 R] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>";
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        page.as_bytes().to_vec(),
        content,
        b"<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /NM (a) /Contents (hi) >>".to_vec(),
        format!("<< /Type /Annot /Subtype /Redact /Rect [100 690 200 710] /NM (m) {m} >>").into_bytes(),
        format!("<< /Type /Annot /Subtype /Square /Rect [300 300 320 320] /NM (c) {c} >>").into_bytes(),
    ];
    let refs: Vec<&[u8]> = objects.iter().map(Vec::as_slice).collect();
    let bytes = laminapdf_test_fixtures::classic(&refs, "<< /Size 8 /Root 1 0 R >>");
    Document::open_bytes(bytes, OpenOptions::new()).unwrap()
}

/// Comment import with Replace keeps an annotation whose deletion would take a mark (a mark and
/// a square grouped with one note, or a square grouped with the mark) and imports the rest of
/// the file.
#[test]
fn replace_keeps_what_shares_a_group_with_a_mark_and_imports_the_rest() {
    let file = r##"<?xml version="1.0" encoding="UTF-8"?><xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve"><annots><square page="0" name="c" rect="400,400,420,420" color="#FF0000"/><square page="0" name="new" rect="450,450,470,470" color="#0000FF"/></annots></xfdf>"##;
    for (m, c) in [
        ("/IRT 5 0 R /RT /Group", "/IRT 5 0 R /RT /Group"),
        ("", "/IRT 6 0 R /RT /Group"),
    ] {
        let mut doc = tied(m, c);
        let (summary, _) = doc
            .import_annotations(file.as_bytes(), &ImportCommentsOptions::new(ImportMode::Replace))
            .unwrap_or_else(|e| panic!("{m} / {c}: {e}"));
        let subtypes: Vec<String> = doc
            .page_annotations(0)
            .unwrap()
            .into_iter()
            .map(|a| a.subtype)
            .collect();
        assert_eq!(
            (doc.redaction_marks().unwrap().len(), summary.added, subtypes.len()),
            (1, 1, 4),
            "{m} / {c}: {subtypes:?}"
        );
    }
}
