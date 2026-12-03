//! Mark an area of a PDF for redaction, accept the mark, and see what applying it would take.
//!
//! A mark is an annotation: it holds the area and how the box will look, never the text under
//! it, and nothing is removed until the marks are applied. The selection says exactly which
//! glyphs go, whole words with them, so a preview and the removal can't disagree.
//!
//! ```sh
//! cargo run -p laminapdf --example mark_for_redaction -- file.pdf <x0> <y0> <x1> <y1> [out-dir]   # an area of page 1, in points from the top left
//! ```

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use laminapdf::{Document, MarkReview, Op, OpenOptions, RectPt, ReviewState, SaveMode, SaveOptions, SetReviewState};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: mark_for_redaction file.pdf <x0> <y0> <x1> <y1> [out-dir]";
    let file = PathBuf::from(args.next().ok_or(usage)?);
    let mut corner = || -> Result<f64, Box<dyn Error>> { Ok(args.next().ok_or(usage)?.parse()?) };
    let (x0, y0, x1, y1) = (corner()?, corner()?, corner()?, corner()?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, marked) = mark(std::fs::read(file)?, RectPt::from_points(x0, y0, x1 - x0, y1 - y0))?;
    print!("{report}");
    std::fs::write(out.join("mark_for_redaction.pdf"), marked)?;
    Ok(())
}

/// `bytes` with `area` of its first page marked and accepted, saved incrementally, and what each
/// mark would take: counts, never the words themselves.
pub(crate) fn mark(bytes: Vec<u8>, area: RectPt) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let mark = doc.mark_redaction_area(0, area)?;
    let id = doc.apply(vec![Op::from(mark)])?.created_annotations.remove(0);
    doc.apply(vec![Op::from(SetReviewState::new(id, ReviewState::Accepted))])?;
    let mut report = String::new();
    for mark in doc.redaction_marks()? {
        let taken = doc.redaction_selection(mark.page, std::slice::from_ref(&mark.mark.area))?;
        let state = if mark.review == MarkReview::Accepted {
            "accepted"
        } else {
            "to review"
        };
        writeln!(
            report,
            "page {}: {state}; glyphs {}, stretches {}, terms {}",
            mark.page + 1,
            taken.glyphs.len(),
            taken.stretches.len(),
            taken.terms.len()
        )?;
    }
    // Marks are annotations, so they save as an update the file's signatures allow.
    let options = SaveOptions::new().with_mode(SaveMode::Incremental);
    Ok((report, doc.save(&options)?.bytes))
}
