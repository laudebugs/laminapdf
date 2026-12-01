//! Hidden text alone ([ADR 0030] §4): the page pass that flags runs, without lines, blocks,
//! tables, reading order or page furniture. `laminapdf check` uses it to count what a failed
//! redaction leaves behind; it reads every page through the same code as [`crate::extract`],
//! so the two can't drift.
//!
//! [ADR 0030]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0030-extraction-output-and-model-plugins.md

use laminapdf_content::{Tee, Visitor};
use laminapdf_model::{Document, Page, Pt};
use laminapdf_syntax::CancelToken;
use laminapdf_text::{PageText, TextExtractor};

use crate::error::ExtractError;
use crate::job::extract_job;
use crate::marks::Marks;
use crate::model::{DropReason, Dropped};
use crate::options::{ExtractOptions, ReadingOrder};
use crate::paint::annots;
use crate::plugins::Models;
use crate::segments::{Covering, Covers, covering};
use crate::tables::TableMode;
use crate::visibility::{Look, flags};

/// The text of `doc`'s pages that a reader can't see: a `dropped` entry for each run, or
/// stretch of a run, that §4's flags leave out (invisible, off the page, tiny, clipped, low
/// contrast, covered), in page order. Artifacts go through the same flags as the rest, so a box
/// over an `Artifact`-marked line still shows as covered; they aren't hidden text themselves.
/// `options` picks the pages and keeps the spans; its reading order, tables, furniture and
/// models don't apply.
///
/// # Errors
/// As [`crate::extract`]: `cancelled` once `cancel` is set (checked before each page),
/// `page-index-out-of-range`, and the document's reading errors.
///
/// Added in 0.2.0.
pub fn hidden_text(
    doc: &Document,
    options: &ExtractOptions,
    cancel: &CancelToken,
) -> Result<Vec<Dropped>, ExtractError> {
    let mut options = options.clone();
    // The order, tables and models don't change which runs are hidden: skip the tree, the
    // table rules and the models. Artifacts stay in the pass, so their hidden stretches show.
    options.reading_order = ReadingOrder::Layout;
    options.tables = TableMode::Off;
    options.drop.furniture = false;
    options.models = Models::default();
    let mut job = extract_job(doc, &options)?;
    job.hidden(doc, cancel)
}

/// A page's text with the reason each glyph is hidden: what [`hidden_glyphs`] reads.
///
/// Added in 0.7.0.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HiddenGlyphs {
    /// The page's text, read in the same walk as the visitor [`hidden_glyphs`] was given.
    pub text: PageText,
    /// For each of [`PageText::glyphs`], the first of §4's flags that hides it (as
    /// [`hidden_text`] reports its run), or `None` for a glyph a reader sees. Here a glyph is
    /// covered only by what the page's content paints over it, not by an annotation.
    pub reasons: Vec<Option<DropReason>>,
    /// For each of [`PageText::glyphs`], whether an annotation's appearance covers it (and no
    /// flag above hides it): a comment's box or an unapplied redaction, which a reader can move
    /// or remove, so the glyph isn't hidden by the page itself.
    pub under_annotations: Vec<bool>,
}

/// The reason each glyph of `page` is hidden, judged as [`hidden_text`] judges its runs: a run's
/// first flag (invisible, off the page, tiny, clipped, low contrast) hides every glyph of the
/// run, and a cover the page's content paints over a glyph hides that glyph (a run whose text
/// isn't its glyphs in drawing order is judged whole). What annotations' appearances cover is
/// listed apart ([`HiddenGlyphs::under_annotations`]). `also` sees every event of the same walk of the content, so
/// a caller can tie the glyphs to the content's operators (an editor's recorder).
///
/// # Errors
/// `cancelled` once `cancel` is set (checked after the walk); the page's reading errors.
///
/// Added in 0.7.0.
pub fn hidden_glyphs(
    doc: &Document,
    page: &Page<'_>,
    also: &mut dyn Visitor,
    cancel: &CancelToken,
) -> Result<HiddenGlyphs, ExtractError> {
    let frame = page.frame()?;
    let mut marks = Marks::new(&frame, false);
    let text = TextExtractor::new().page_with(doc, page, &mut Tee(&mut marks, also))?;
    let (_, covers, backdrops, _) = marks.finish();
    let annotation_covers = Covers::new(annots::covers(doc, page, &frame, cancel)?);
    if cancel.is_cancelled() {
        return Err(ExtractError::Cancelled);
    }
    let covers = Covers::new(covers);
    let mut under_annotations = vec![false; text.glyphs.len()];
    let (width, height, unit) = (frame.width(), frame.height(), frame.user_unit());
    let mut reasons: Vec<Option<DropReason>> = vec![None; text.glyphs.len()];
    for run in &text.runs {
        let size = Pt::new(run.font_size * unit);
        let flags = flags(&Look::of(run), &run.bounds, size, width, height, &backdrops);
        let slots = reasons.get_mut(run.glyphs.clone()).unwrap_or_default();
        if let Some(reason) = flags.reasons().first().copied() {
            slots.fill(Some(reason));
            continue;
        }
        let glyphs = text.glyphs.get(run.glyphs.clone()).unwrap_or_default();
        mark_covered(
            glyphs,
            run,
            &annotation_covers,
            under_annotations.get_mut(run.glyphs.clone()).unwrap_or_default(),
        );
        match covering(glyphs, run, &covers) {
            Covering::Whole(covered) => {
                if covered {
                    slots.fill(Some(DropReason::Covered));
                }
            }
            Covering::Glyphs(mask) => {
                for ((slot, covered), glyph) in slots.iter_mut().zip(mask).zip(glyphs) {
                    if covered && !glyph.text.trim().is_empty() {
                        *slot = Some(DropReason::Covered);
                    }
                }
            }
        }
    }
    for (under, reason) in under_annotations.iter_mut().zip(&reasons) {
        *under &= reason.is_none();
    }
    Ok(HiddenGlyphs {
        text,
        reasons,
        under_annotations,
    })
}

/// Marks in `slots` the glyphs of `run` that `covers` cover, as [`covering`] judges them.
fn mark_covered(
    glyphs: &[laminapdf_text::Glyph],
    run: &laminapdf_text::PageTextRun,
    covers: &Covers,
    slots: &mut [bool],
) {
    match covering(glyphs, run, covers) {
        Covering::Whole(covered) => slots.fill(covered),
        Covering::Glyphs(mask) => {
            for ((slot, covered), glyph) in slots.iter_mut().zip(mask).zip(glyphs) {
                *slot = covered && !glyph.text.trim().is_empty();
            }
        }
    }
}
