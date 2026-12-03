//! Marking for redaction across the boundary (the extract and text modules, which read text):
//! the edits that mark a selection's line boxes or an area (`markRedaction`,
//! `markRedactionArea`), the review list (`redactionMarks`) and what a set of marks takes
//! (`redactionSelection`), each in page space. The `markRedaction` op itself, and the review
//! (`setReviewState`), the look (`updateAnnot`) and deleting a mark (`deleteAnnot`), cross through
//! `apply` in every module.

use laminapdf::{
    MarkReview, PageRedactMark, PageRedactSelection, PointPt, Redact, RedactArea, RedactTerm, SelectionWarning,
    TermKind,
};
use serde::Serialize;
use tsify::Tsify;
use wasm_bindgen::prelude::*;

use crate::convert::{from_js, to_js};
use crate::document::WasmDocument;
use crate::error::{JsResult, lamina_error};

/// A page-space rectangle from its corners.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> laminapdf::RectPt {
    laminapdf::RectPt::new(
        laminapdf::Pt::new(x0),
        laminapdf::Pt::new(y0),
        laminapdf::Pt::new(x1),
        laminapdf::Pt::new(y1),
    )
}

/// A quad in page space: eight numbers, the corners upper left, upper right, lower left, lower
/// right, each `x, y`.
fn quad(corners: &[PointPt; 4]) -> [f64; 8] {
    let mut out = [0.0; 8];
    for (slot, value) in out.iter_mut().zip(corners.iter().flat_map(|p| [p.x.get(), p.y.get()])) {
        *slot = value;
    }
    out
}

/// A redaction mark as a review list shows it, in page space.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RedactMarkJs {
    /// The annotation's ID (`a12.0`).
    id: String,
    /// Its page, from 0.
    page: u32,
    /// What it covers (user space, as the op takes it) and how it looks once applied.
    #[tsify(type = "Redact")]
    mark: Redact,
    /// Its boxes in page space, eight numbers each.
    quads: Vec<[f64; 8]>,
    /// `"toReview"`, `"accepted"` or `"rejected"`.
    review: &'static str,
    /// Who marked it.
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    /// The text under it now (document text).
    text: String,
    /// Whether it meets a signature's widget.
    touches_signature: bool,
    /// Whether another tool gave it an overlay form, which applying ignores.
    has_overlay_form: bool,
    /// What it takes on its own, line by line, with the fixed boxes applying draws.
    stretches: Vec<RedactStretchJs>,
    /// Its selection's warnings, as `RedactSelectionJs.warnings` gives them.
    warnings: Vec<&'static str>,
}

impl From<PageRedactMark> for RedactMarkJs {
    fn from(m: PageRedactMark) -> Self {
        let selection = RedactSelectionJs::from(m.selection);
        Self {
            stretches: selection.stretches,
            warnings: selection.warnings,
            id: m.id.to_string(),
            page: m.page,
            quads: m.quads.iter().map(quad).collect(),
            review: match m.review {
                MarkReview::Accepted => "accepted",
                MarkReview::Rejected => "rejected",
                _ => "toReview",
            },
            author: m.author,
            text: m.text,
            touches_signature: m.touches_signature,
            has_overlay_form: m.has_overlay_form,
            mark: m.mark,
        }
    }
}

/// One stretch of taken text, in page space.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RedactStretchJs {
    /// The text it removes (document text).
    text: String,
    /// The box its glyphs cover.
    covers: [f64; 8],
    /// The fixed 2 em box applying draws instead; left out for invisible text.
    #[serde(skip_serializing_if = "Option::is_none")]
    snapped: Option<[f64; 8]>,
    /// Whether its glyphs are invisible (an OCR layer).
    invisible: bool,
}

/// A term the selection suggests.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RedactTermJs {
    /// As the page shows it (document text).
    text: String,
    /// Folded for matching.
    folded: String,
    /// `"stretch"` or `"word"`.
    kind: &'static str,
    /// Whether it starts ticked.
    ticked: bool,
}

impl From<RedactTerm> for RedactTermJs {
    fn from(t: RedactTerm) -> Self {
        Self {
            kind: if t.kind == TermKind::Stretch { "stretch" } else { "word" },
            text: t.text,
            folded: t.folded,
            ticked: t.ticked,
        }
    }
}

/// What a set of marks takes on one page, in page space.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RedactSelectionJs {
    /// The box of every glyph taken.
    glyphs: Vec<[f64; 8]>,
    /// The taken text, line by line.
    stretches: Vec<RedactStretchJs>,
    /// The boxes kept from the marks where they cover no text.
    areas: Vec<[f64; 8]>,
    /// The terms suggested for the other layers.
    terms: Vec<RedactTermJs>,
    /// `"ocr-may-not-line-up"`: an area took no text on a page with recognised text;
    /// `"unreadable-text"`: the page shows text the selection couldn't place, so a preview of
    /// it fails.
    warnings: Vec<&'static str>,
}

impl From<PageRedactSelection> for RedactSelectionJs {
    fn from(s: PageRedactSelection) -> Self {
        Self {
            glyphs: s.glyphs.iter().map(quad).collect(),
            stretches: s
                .stretches
                .into_iter()
                .map(|t| RedactStretchJs {
                    covers: quad(&t.covers),
                    snapped: t.snapped.as_ref().map(quad),
                    text: t.text,
                    invisible: t.invisible,
                })
                .collect(),
            areas: s.areas.iter().map(quad).collect(),
            terms: s.terms.into_iter().map(RedactTermJs::from).collect(),
            warnings: s
                .warnings
                .iter()
                .map(|w| match w {
                    SelectionWarning::OcrMayNotLineUp => "ocr-may-not-line-up",
                    SelectionWarning::UnreadableText => "unreadable-text",
                    // A warning this version doesn't name: the page can't be trusted either.
                    _ => "unreadable-text",
                })
                .collect(),
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// The edit that marks text of page `page` for redaction: `lines` are the text's boxes, one
    /// per line, each `[x0, y0, x1, y1]` in page space, as a selection gives them. Its arguments
    /// are a `markRedaction` op's; the mark carries no text.
    ///
    /// # Errors
    /// `invalid-argument` for lines that aren't boxes; `invalid-op` for none;
    /// `page-index-out-of-range`.
    #[wasm_bindgen(js_name = markRedaction, unchecked_return_type = "MarkRedaction")]
    pub fn mark_redaction(
        &self,
        page: u32,
        #[wasm_bindgen(unchecked_param_type = "[number, number, number, number][]")] lines: &JsValue,
    ) -> JsResult<JsValue> {
        let boxes: Vec<[f64; 4]> = from_js(lines, "lines")?;
        let lines: Vec<_> = boxes.iter().map(|&[x0, y0, x1, y1]| rect(x0, y0, x1, y1)).collect();
        let op = self
            .shared()
            .borrow()
            .mark_redaction(page, &lines)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&op))
    }

    /// The edit that marks `area` (`[x0, y0, x1, y1]` in page space) of page `page` for
    /// redaction.
    ///
    /// # Errors
    /// `invalid-argument` for an area that isn't a box; `page-index-out-of-range`.
    #[wasm_bindgen(js_name = markRedactionArea, unchecked_return_type = "MarkRedaction")]
    pub fn mark_redaction_area(
        &self,
        page: u32,
        #[wasm_bindgen(unchecked_param_type = "[number, number, number, number]")] area: &JsValue,
    ) -> JsResult<JsValue> {
        let [x0, y0, x1, y1]: [f64; 4] = from_js(area, "area")?;
        let op = self
            .shared()
            .borrow()
            .mark_redaction_area(page, rect(x0, y0, x1, y1))
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&op))
    }

    /// The redaction marks in page order, each with its review state and the text under it now.
    ///
    /// # Errors
    /// `data-pending` and the reading errors.
    #[wasm_bindgen(js_name = redactionMarks, unchecked_return_type = "RedactMarkJs[]")]
    pub fn redaction_marks(&self) -> JsResult<JsValue> {
        let marks = self.shared().borrow().redaction_marks().map_err(|e| lamina_error(&e))?;
        Ok(to_js(&marks.into_iter().map(RedactMarkJs::from).collect::<Vec<_>>()))
    }

    /// Exactly what the marks `areas` (as each mark's `mark.area` gives them) take on page
    /// `page`: the glyphs, the stretches they make, the parts of area marks over no text, and
    /// the terms they suggest.
    ///
    /// # Errors
    /// `invalid-argument` for areas that aren't ones; `page-index-out-of-range`;
    /// `limit-exceeded` and the page's reading errors.
    #[wasm_bindgen(js_name = redactionSelection, unchecked_return_type = "RedactSelectionJs")]
    pub fn redaction_selection(
        &self,
        page: u32,
        #[wasm_bindgen(unchecked_param_type = "RedactArea[]")] areas: &JsValue,
    ) -> JsResult<JsValue> {
        let areas: Vec<RedactArea> = from_js(areas, "areas")?;
        let selection = self
            .shared()
            .borrow()
            .redaction_selection(page, &areas)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&RedactSelectionJs::from(selection)))
    }
}
