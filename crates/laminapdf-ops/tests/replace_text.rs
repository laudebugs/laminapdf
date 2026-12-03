//! `ReplaceText` and `plan_replace_text` (todo E7g, ADR 0022 §5): the matches of a search
//! replaced in one op, in the fonts they are set in, and the ones that can't be, said beforehand.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{classic, open, snapshot, stream_body};
use laminapdf_model::PageId;
use laminapdf_ops::{
    BlobStore, ContentTextRun, Document, Op, Origin, ReplaceText, TextReplacement, TextRunRef, plan_replace_text,
    text_runs,
};
use laminapdf_text::TextExtractor;

/// Two text objects: a line with two `o`s and a sentence in a second object below it.
const TWO_OBJECTS: &[u8] =
    b"BT /F1 12 Tf 20 150 Td (Hello world) Tj ET\nBT /F1 12 Tf 20 120 Td (look no hands) Tj ET\n";

fn page_with(content: &[u8], font: &[u8]) -> Document {
    let content = stream_body("", content);
    let objects: [&[u8]; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
        &content,
        font,
    ];
    open(&classic(&objects, "<< /Size 6 /Root 1 0 R >>"))
}

fn helvetica(content: &[u8]) -> Document {
    page_with(content, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
}

fn page(doc: &Document) -> PageId {
    doc.pages().unwrap().get(0).unwrap().id().clone()
}

fn runs(doc: &Document) -> Vec<ContentTextRun> {
    text_runs(doc, &page(doc)).unwrap()
}

fn lines(doc: &Document) -> Vec<String> {
    let pages = doc.pages().unwrap();
    TextExtractor::new().page(doc, &pages.get(0).unwrap()).unwrap().lines()
}

/// Every match of `needle` in the runs, as a replacement by `with`.
fn matches(doc: &Document, needle: &str, with: &str) -> Vec<TextReplacement> {
    let mut out = Vec::new();
    for run in runs(doc) {
        for (at, _) in run.text.match_indices(needle) {
            let glyph = u32::try_from(run.text[..at].chars().count()).unwrap();
            let len = u32::try_from(needle.chars().count()).unwrap();
            out.push(TextReplacement::new(
                page(doc),
                TextRunRef::new(run.run.object, run.run.start + glyph, run.run.start + glyph + len),
                with.to_owned(),
            ));
        }
    }
    out
}

fn replace(doc: &mut Document, edits: Vec<TextReplacement>) -> laminapdf_ops::Result<()> {
    doc.apply_all(Origin::Local, [Op::from(ReplaceText::new(edits))])
        .map(drop)
}

#[test]
fn replacing_every_match_should_change_each_one_in_one_op_and_one_undo_step() {
    let mut doc = helvetica(TWO_OBJECTS);
    let empty = snapshot(&doc);
    let edits = matches(&doc, "o", "0");
    assert_eq!(edits.len(), 5);
    replace(&mut doc, edits).unwrap();
    assert_eq!(lines(&doc), ["Hell0 w0rld", "l00k n0 hands"]);
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), empty);
}

#[test]
fn matches_of_different_lengths_in_one_object_should_not_disturb_one_another() {
    let mut doc = helvetica(TWO_OBJECTS);
    let mut edits = matches(&doc, "l", "LL");
    edits.extend(matches(&doc, "o", ""));
    replace(&mut doc, edits).unwrap();
    assert_eq!(lines(&doc), ["HeLLLL wrLLd", "LLk n hands"]);
}

#[test]
fn deleting_the_text_of_an_object_should_not_lose_the_matches_below_it() {
    let mut doc = helvetica(TWO_OBJECTS);
    let all = runs(&doc);
    let mut edits = vec![TextReplacement::new(page(&doc), all[0].run, String::new())];
    edits.extend(matches(&doc, "hands", "feet"));
    replace(&mut doc, edits).unwrap();
    assert_eq!(lines(&doc), ["look no feet"]);
}

#[test]
fn a_match_that_cannot_be_drawn_should_fail_the_op_and_change_nothing() {
    let mut doc = helvetica(TWO_OBJECTS);
    let mut edits = matches(&doc, "Hello", "Howdy");
    edits.extend(matches(&doc, "hands", "日本"));
    let before = snapshot(&doc);
    let error = replace(&mut doc, edits).unwrap_err();
    assert_eq!(error.code(), "missing-glyph");
    assert_eq!(snapshot(&doc), before);
    assert_eq!(lines(&doc), ["Hello world", "look no hands"]);
}

#[test]
fn matches_that_share_a_glyph_or_none_at_all_should_be_refused() {
    let mut doc = helvetica(TWO_OBJECTS);
    let hello = runs(&doc)[0].run;
    let overlap = vec![
        TextReplacement::new(page(&doc), TextRunRef::new(hello.object, 0, 3), "a".to_owned()),
        TextReplacement::new(page(&doc), TextRunRef::new(hello.object, 2, 5), "b".to_owned()),
    ];
    assert_eq!(replace(&mut doc, overlap).unwrap_err().code(), "invalid-op");
    assert_eq!(replace(&mut doc, Vec::new()).unwrap_err().code(), "invalid-op");
}

#[test]
fn a_stale_name_should_fail_the_op() {
    let mut doc = helvetica(TWO_OBJECTS);
    let mut edits = matches(&doc, "Hello", "Howdy");
    edits[0].run.object.hash ^= 1;
    assert_eq!(replace(&mut doc, edits).unwrap_err().code(), "content-object-stale");
}

#[test]
fn planning_should_report_each_match_and_name_the_ones_to_skip() {
    let doc = helvetica(TWO_OBJECTS);
    let mut edits = matches(&doc, "Hello", "Howdy");
    edits.extend(matches(&doc, "hands", "日本"));
    let op = ReplaceText::new(edits);
    let plan = plan_replace_text(&doc, &op, &BlobStore::default());
    let verdicts: Vec<(usize, Result<(), &str>)> = plan
        .iter()
        .map(|p| {
            (
                p.index,
                p.outcome.as_ref().map(|_| ()).map_err(laminapdf_ops::Error::code),
            )
        })
        .collect();
    assert_eq!(verdicts, [(0, Ok(())), (1, Err("missing-glyph"))]);
    assert!(!doc.is_dirty());
}

#[test]
fn a_read_only_match_should_be_planned_as_one_to_skip() {
    let doc = page_with(
        b"BT /F1 12 Tf 7 Tr 20 150 Td (Hello world) Tj ET\n",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    );
    let op = ReplaceText::new(matches(&doc, "Hello", "Howdy"));
    let plan = plan_replace_text(&doc, &op, &BlobStore::default());
    assert_eq!(plan.len(), 1);
    assert_eq!(
        plan[0].outcome.as_ref().map(|_| ()).map_err(laminapdf_ops::Error::code),
        Err("content-not-editable")
    );
}

#[test]
fn replacing_two_hundred_matches_should_finish_and_undo() {
    let content: Vec<u8> = (0..100)
        .flat_map(|n| format!("BT /F1 8 Tf 10 {} Td (foo bar foo) Tj ET\n", 190 - n * 2).into_bytes())
        .collect();
    let mut doc = helvetica(&content);
    let empty = snapshot(&doc);
    let edits = matches(&doc, "foo", "baz");
    assert_eq!(edits.len(), 200);
    replace(&mut doc, edits).unwrap();
    // The lines sit 2 points apart, so extraction runs them together: count the words.
    let text = lines(&doc).join(" ");
    assert_eq!((text.matches("baz").count(), text.matches("foo").count()), (200, 0));
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), empty);
}
