//! Field suggestions on flat forms ([`suggest_fields`]): where a page draws a place to write, by
//! rules alone ([ADR 0030] §6 keeps models out of core crates). The places are closed boxes and
//! shaded boxes, a row of touching cells (a comb), a ruling line with a label beside it, runs of
//! underscores or dots, and small squares. The text beside each gives its label, and the label
//! its kind. Areas an existing widget covers get no suggestion.
//!
//! A suggestion is data, never an op: accepting one is a `CreateField` ([E9 plan §2.5]). The
//! walk is bounded: it reads at most [`MAX_RULES`] rules and [`MAX_CANDIDATES`] places a page,
//! whatever the file draws, and never indexes into file data without checking.
//!
//! [ADR 0030]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0030-extraction-output-and-model-plugins.md
//! [E9 plan §2.5]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#25-automatic-field-detection

mod classify;
mod geom;
mod label;
mod shapes;
mod text;

use laminapdf_cos::{absent_if_malformed, tolerant};
use laminapdf_model::{Document, RectPt};
use laminapdf_syntax::{CancelToken, Object};
use laminapdf_text::TextExtractor;

use crate::error::ExtractError;
use crate::marks::Marks;
use geom::R;

/// The most ruling lines of each direction a page's detection reads; the rest are ignored.
pub(crate) const MAX_RULES: usize = 1_500;
/// The most places a page's detection keeps, before the labels are read.
pub(crate) const MAX_CANDIDATES: usize = 2_000;

/// The most suggestions [`suggest_fields`] gives for a page.
///
/// Added in 0.7.0.
pub const MAX_SUGGESTIONS: usize = MAX_CANDIDATES;

/// What kind of field a suggestion would make.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SuggestedKind {
    /// A text field, one line or several ([`FieldSuggestion::multiline`]).
    Text,
    /// A text field whose label asks for a date. PDF has no date field type: accepting it makes
    /// a text field with a date format.
    Date,
    /// A check box: a small square.
    CheckBox,
    /// One button of a radio group ([`FieldSuggestion::group`]).
    Radio,
    /// A signature field: a label such as "Signature" beside a box or a rule.
    Signature,
}

impl SuggestedKind {
    /// Every kind, so a binding can check that it names each.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [Self::Text, Self::Date, Self::CheckBox, Self::Radio, Self::Signature];
}

/// What the detector saw that made it suggest a field.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SuggestionReason {
    /// A closed box drawn with lines.
    ClosedBox,
    /// A filled box with nothing in it, as a shaded field.
    ShadedBox,
    /// A cell of a row, with its caption inside at the top: the field is the rest of the cell.
    CaptionedCell,
    /// A row of touching cells of one size, such as the digits of a number.
    Comb,
    /// A ruling line with a label beside or under it.
    Underline,
    /// A run of underscores.
    Underscores,
    /// A run of dots, with a label before it.
    Dots,
    /// A small square.
    SmallSquare,
}

impl SuggestionReason {
    /// Every reason, so a binding can check that it names each.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 8] = [
        Self::ClosedBox,
        Self::ShadedBox,
        Self::CaptionedCell,
        Self::Comb,
        Self::Underline,
        Self::Underscores,
        Self::Dots,
        Self::SmallSquare,
    ];
}

/// A field the page seems to ask for.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldSuggestion {
    /// The kind of field.
    pub kind: SuggestedKind,
    /// Where it would go, in top-left page space ([ADR 0027]).
    ///
    /// [ADR 0027]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0027-coordinates-units-and-page-indexing.md
    pub rect: RectPt,
    /// The text beside it: the label before it on its line, the caption above, inside or below
    /// it, or for a check box or radio button the text after it. For a radio button, its own
    /// option; [`FieldSuggestion::question`] has the question.
    pub label: Option<String>,
    /// What the detector saw.
    pub reason: SuggestionReason,
    /// Whether the field is tall enough for several lines of text.
    pub multiline: bool,
    /// The radio group a [`SuggestedKind::Radio`] suggestion belongs to: the same number on
    /// every button of one group, counted from 0 on the page. `None` for every other kind.
    pub group: Option<u32>,
    /// The question over a radio group, on every button of it.
    pub question: Option<String>,
}

/// The fields `page` (0-based) of `doc` seems to ask for, top to bottom and left to right, from
/// its ruling lines, boxes, runs of underscores or dots, and the text beside them. Only the
/// page's painted content is read, and the same page gives the same list. Areas an existing
/// widget covers get no suggestion.
///
/// # Errors
/// `page-index-out-of-range`; `cancelled` once `cancel` is set; the reading errors of the
/// page's content (`strict`, the limits, `data-pending`).
///
/// Added in 0.7.0.
pub fn suggest_fields(doc: &Document, page: usize, cancel: &CancelToken) -> Result<Vec<FieldSuggestion>, ExtractError> {
    let pages = doc.pages()?;
    let count = pages.len();
    let page_ref = pages
        .get(page)
        .ok_or(ExtractError::PageIndexOutOfRange { index: page, count })?;
    if cancel.is_cancelled() {
        return Err(ExtractError::Cancelled);
    }
    let frame = page_ref.frame()?;
    let mut marks = Marks::for_fields(&frame);
    let text = TextExtractor::new().page_with(doc, &page_ref, &mut marks)?;
    let (edges, _, _, _) = marks.finish();
    if cancel.is_cancelled() {
        return Err(ExtractError::Cancelled);
    }
    let widgets = widget_rects(doc, &page_ref, &frame)?;
    let bounds = R::new(0.0, 0.0, frame.width().get(), frame.height().get());
    let chunks = text::chunks(&text);
    let found = shapes::candidates(edges.as_ref(), &chunks, bounds, cancel);
    if cancel.is_cancelled() {
        return Err(ExtractError::Cancelled);
    }
    let out = classify::suggestions(found, &chunks, &widgets, bounds, cancel);
    if cancel.is_cancelled() {
        return Err(ExtractError::Cancelled);
    }
    Ok(out)
}

/// The page's widget annotations' rectangles in page space: what existing fields cover.
fn widget_rects(
    doc: &Document,
    page: &laminapdf_model::Page<'_>,
    frame: &laminapdf_model::PageFrame,
) -> Result<Vec<R>, ExtractError> {
    let mut out = Vec::new();
    let Some(annots) = absent_if_malformed(page.annots())? else {
        return Ok(out);
    };
    for annot in annots.into_iter().take(MAX_CANDIDATES * 4) {
        let rect = tolerant(widget_rect(doc, annot, frame))?;
        out.extend(rect.flatten());
    }
    Ok(out)
}

fn widget_rect(
    doc: &Document,
    annot: laminapdf_syntax::ObjRef,
    frame: &laminapdf_model::PageFrame,
) -> laminapdf_cos::Result<Option<R>> {
    let object = doc.resolve(annot)?;
    let Some(dict) = object.as_dict() else {
        return Ok(None);
    };
    if !matches!(dict.get("Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Widget") {
        return Ok(None);
    }
    Ok(doc
        .annotation_rect(dict)?
        .map(|r| R::from_rect(&frame.rect_to_page(&r)))
        .filter(R::finite))
}
