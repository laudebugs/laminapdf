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
