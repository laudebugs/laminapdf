//! Marking text and areas for redaction and reviewing the marks (E12 plan §2), in page space
//! (ADR 0027): the edits that mark a selection's line boxes or a drawn area
//! ([`Document::mark_redaction`], [`Document::mark_redaction_area`]), the review list
//! ([`Document::redaction_marks`]) and exactly what a set of marks takes
//! ([`Document::redaction_selection`]), which a preview draws.
//!
//! A mark holds geometry and a look, never the text under it. Nothing is removed until the marks
//! are applied, which a later release adds.

use laminapdf_model::{AnnotId, PageFrame, PointPt, RectPt, UserSpacePoint};
use laminapdf_ops::{
    MarkRedaction, MarkReview, Redact, RedactArea, RedactTerm, SelectionWarning, redaction_marks, redaction_selection,
};

use crate::document::Document;
use crate::error::{Error, Result};

/// A redaction mark as a review list shows it, in its page's space.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PageRedactMark {
    /// The annotation.
    pub id: AnnotId,
    /// Its page, from 0.
    pub page: u32,
    /// What it covers and how it looks once applied, in user space as the op takes it: pass
    /// `mark.area` to [`Document::redaction_selection`].
    pub mark: Redact,
    /// Its boxes in page space: one per line of a text mark, the area of an area mark. Corners
    /// in the order upper left, upper right, lower left, lower right.
    pub quads: Vec<[PointPt; 4]>,
    /// Its latest review state.
    pub review: MarkReview,
    /// Who marked it.
    pub author: Option<String>,
    /// The text under it now, as [`Document::redaction_selection`] takes it.
    pub text: String,
    /// Whether it meets a signature's widget: applying it removes the signature's appearance.
    pub touches_signature: bool,
    /// Whether another tool gave it an `/RO` overlay, which applying ignores.
    pub has_overlay_form: bool,
    /// What it takes on its own: its stretches, with the fixed boxes applying draws, and its
    /// warnings (`UnreadableText` when its page shows text that can't be judged).
    pub selection: PageRedactSelection,
}

/// One stretch of taken text on a line, in page space.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PageRedactStretch {
    /// The text it removes.
    pub text: String,
    /// The box its glyphs cover.
    pub covers: [PointPt; 4],
    /// The fixed 2 em box applying draws in its place; `None` for invisible (OCR) text.
    pub snapped: Option<[PointPt; 4]>,
    /// Whether its glyphs are invisible.
    pub invisible: bool,
}

/// What a set of marks on one page takes, in page space ([`laminapdf_ops::RedactSelection`]).
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PageRedactSelection {
    /// The box of every glyph taken, in content order.
    pub glyphs: Vec<[PointPt; 4]>,
    /// The taken text as stretches, line by line.
    pub stretches: Vec<PageRedactStretch>,
    /// The boxes kept from the marks where they cover no text.
    pub areas: Vec<[PointPt; 4]>,
    /// The terms the stretches suggest for the other layers.
    pub terms: Vec<RedactTerm>,
    /// What to check.
    pub warnings: Vec<SelectionWarning>,
}

impl Document {
    /// The edit that marks text of page `page` (0-based) for redaction: `lines` are the text's
    /// boxes in page space, one per line, as a selection gives them. The mark carries no text:
    /// not the selection's, not a description.
    ///
    /// ```
    /// # fn sample() -> Vec<u8> { std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/redaction/text-line.pdf")).unwrap() }
    /// use laminapdf::{Document, MarkReview, Op, OpenOptions, RectPt};
    ///
    /// let mut doc = Document::open_bytes(sample(), OpenOptions::default())?;
    /// // The first line's name, as a selection's box gives it (page space, y down).
    /// let mark = doc.mark_redaction(0, &[RectPt::from_points(126.0, 80.0, 80.0, 14.0)])?;
    /// let id = doc.apply(vec![Op::from(mark)])?.created_annotations.remove(0);
    /// let marks = doc.redaction_marks()?;
    /// assert_eq!((&marks[0].id, marks[0].review), (&id, MarkReview::ToReview));
    /// assert!(marks[0].text.contains("SECRET"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// `invalid-op` for no lines; `page-index-out-of-range`; reading errors (the page tree).
    ///
    /// Added in 0.9.0.
    pub fn mark_redaction(&self, page: u32, lines: &[RectPt]) -> Result<MarkRedaction> {
        if lines.is_empty() {
            return Err(laminapdf_ops::Error::InvalidOp("a mark on text needs one line or more").into());
        }
        let (id, frame) = self.page_frame(page)?;
        let quads = lines
            .iter()
            .map(|l| {
                [
                    PointPt::new(l.x0, l.y0),
                    PointPt::new(l.x1, l.y0),
                    PointPt::new(l.x0, l.y1),
                    PointPt::new(l.x1, l.y1),
                ]
                .map(|p| frame.to_user_space(p))
            })
            .collect();
        Ok(MarkRedaction::new(id, RedactArea::text(quads)))
    }

    /// The edit that marks `area` of page `page` (0-based, page space) for redaction: whatever
    /// is drawn there, text, images or paths.
    ///
    /// # Errors
    /// `page-index-out-of-range`; reading errors (the page tree).
    ///
    /// Added in 0.9.0.
    pub fn mark_redaction_area(&self, page: u32, area: RectPt) -> Result<MarkRedaction> {
        let (id, frame) = self.page_frame(page)?;
        Ok(MarkRedaction::new(
            id,
            RedactArea::area(crate::links::user_rect(&frame, &[area])),
        ))
    }

    /// The document's redaction marks in page order, with each one's review state and the text
    /// under it now. A mark another tool made, with no review state, is to review.
    ///
    /// # Errors
    /// The reading errors of the pages and their text.
    ///
    /// Added in 0.9.0.
    pub fn redaction_marks(&self) -> Result<Vec<PageRedactMark>> {
        let pages = self.ops().pages()?;
        let mut frames = Vec::with_capacity(pages.len());
        for page in pages.iter() {
            frames.push(page.frame()?);
        }
        drop(pages);
        let marks = redaction_marks(self.ops())?;
        Ok(marks
            .into_iter()
            .filter_map(|m| {
                let frame = frames.get(m.page_index)?;
                Some(PageRedactMark {
                    selection: in_page_space(frame, m.selection),
                    page: u32::try_from(m.page_index).unwrap_or(u32::MAX),
                    quads: m.mark.area.quads().iter().map(|q| page_quad(frame, q)).collect(),
                    id: m.id,
                    review: m.review,
                    author: m.author,
                    text: m.text,
                    touches_signature: m.touches_signature,
                    has_overlay_form: m.has_overlay_form,
                    mark: m.mark,
                })
            })
            .collect())
    }

    /// Exactly what the marks `areas` (user space, as [`PageRedactMark::mark`] holds them) take
    /// on page `page` (0-based): every glyph whose box meets one, whole words with them, the
    /// stretches they make, the parts of area marks over no text, and the terms they suggest
    /// ([`laminapdf_ops::redaction_selection`]). A preview draws this; applying removes the same.
    ///
    /// # Errors
    /// `page-index-out-of-range`; `limit-exceeded` and the page's reading errors.
    ///
    /// Added in 0.9.0.
    pub fn redaction_selection(&self, page: u32, areas: &[RedactArea]) -> Result<PageRedactSelection> {
        let (id, frame) = self.page_frame(page)?;
        let selection = redaction_selection(self.ops(), &id, areas).map_err(Error::from)?;
        Ok(in_page_space(&frame, selection))
    }
}

/// A selection in its page's space.
fn in_page_space(frame: &PageFrame, selection: laminapdf_ops::RedactSelection) -> PageRedactSelection {
    PageRedactSelection {
        glyphs: selection.glyphs.iter().map(|g| page_quad(frame, &g.quad)).collect(),
        stretches: selection
            .stretches
            .iter()
            .map(|s| PageRedactStretch {
                text: s.text.clone(),
                covers: page_quad(frame, &s.covers),
                snapped: s.snapped.as_ref().map(|q| page_quad(frame, q)),
                invisible: s.invisible,
            })
            .collect(),
        areas: selection.areas.iter().map(|q| page_quad(frame, q)).collect(),
        terms: selection.terms,
        warnings: selection.warnings,
    }
}

/// A user-space quad in page space, corner by corner.
fn page_quad(frame: &PageFrame, q: &[UserSpacePoint; 4]) -> [PointPt; 4] {
    q.map(|p| frame.to_page(p))
}
