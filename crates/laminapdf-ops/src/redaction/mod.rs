//! Reading redaction marks and what applying them would take (E12 plan §2, §3.1, §4):
//! [`redaction_marks`] lists the `Redact` annotations with their review state and the text
//! under each now, and [`redaction_selection`] says exactly which glyphs a set of marks takes,
//! the boxes they become and the terms they suggest. The preview draws from the selection and
//! applying removes from it, so the two can't disagree.
//!
//! Both read; neither changes the document. What they return holds document text (the marked
//! words), which is the reader's to show and never goes into an op, a log or a report.

mod geometry;
mod select;
mod terms;

use laminapdf_cos::{ObjRef, Object};
use laminapdf_model::{AnnotId, AnnotSubtype, PageFrame, PageId, StateModel, UserSpacePoint};
use laminapdf_text::{PageText, TextExtractor, is_right_to_left};

use crate::annot::{Redact, RedactArea};
use crate::error::{Error, Result};
use geometry::{P, Quad, rect_quad, subtract};
use select::{GlyphIn, box_of, covers, select, snapped, stretches};
pub use terms::{RedactTerm, TermKind};

/// A glyph a selection takes.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SelectedGlyph {
    /// Its position among the page's glyphs as `laminapdf-text`'s extractor reads them, in the
    /// order the content shows them.
    pub index: usize,
    /// Which text-showing operator drew it ([`laminapdf_text::Glyph::show`]).
    pub show: u32,
    /// Its box in user space, corners as `/QuadPoints` orders them: upper left, upper right,
    /// lower left, lower right.
    pub quad: [UserSpacePoint; 4],
    /// Whether it is drawn invisibly (text rendering mode 3 or 7, an OCR layer).
    pub invisible: bool,
}

/// A stretch of taken glyphs on one line: what applying replaces with one box.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RedactStretch {
    /// Its glyphs: indices into [`RedactSelection::glyphs`].
    pub glyphs: std::ops::Range<usize>,
    /// The text it removes, white space collapsed.
    pub text: String,
    /// The box its glyphs cover, along their line, in user space (`/QuadPoints` order).
    pub covers: [UserSpacePoint; 4],
    /// The fixed 2 em box applying draws in its place (E12 plan §3.2): `None` for invisible
    /// text, which keeps its place under the scan's blanked pixels.
    pub snapped: Option<[UserSpacePoint; 4]>,
    /// Whether its glyphs are invisible (an OCR layer).
    pub invisible: bool,
}

/// Something a person should know before trusting a selection.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SelectionWarning {
    /// An area mark took no text on a page with invisible (OCR) text: the recognised text may
    /// not line up with the scan.
    OcrMayNotLineUp,
}

/// What a set of marks on one page takes (E12 plan §3.1): the glyphs, the stretches they make
/// on each line, the parts of area marks that cover no text, and the terms they suggest.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct RedactSelection {
    /// Every glyph taken, in content order.
    pub glyphs: Vec<SelectedGlyph>,
    /// The taken glyphs as stretches, line by line.
    pub stretches: Vec<RedactStretch>,
    /// The boxes kept from the marks themselves, in user space (`/QuadPoints` order): the parts
    /// of area marks that cover no text (images, drawings), and the quads of a text mark that
    /// took no visible text. Applying blanks what is under them.
    pub areas: Vec<[UserSpacePoint; 4]>,
    /// The terms the stretches suggest for scrubbing other layers (§4).
    pub terms: Vec<RedactTerm>,
    /// What the person should check.
    pub warnings: Vec<SelectionWarning>,
}

/// Exactly what the marks `areas` on `page` take (E12 plan §3.1): every glyph whose box (its
/// quad joined with its own drawing box, `laminapdf_text::Glyph::ink`) meets a mark in an
/// area greater than zero, whatever its visibility, invisible glyphs within 1 point; then the
/// whole word of any glyph taken, in scripts written with spaces (UAX #29). The taken glyphs
/// make stretches, one per line and run of consecutive glyphs, each with the box it covers and
/// the 2 em box applying draws instead (§3.2). An area mark keeps its own box only where it
/// covers no text; a text mark that takes no visible text keeps its quads. The terms are the
/// stretches' text, ticked, and their single words of four letters or more that aren't
/// stopwords, unticked (§4).
///
/// The selection reads the page's glyphs as `laminapdf-text`'s extractor does, Form XObjects
/// included. A page whose content can't be read fails rather than taking less.
///
/// ```
/// # #[cfg(feature = "content-edit")] {
/// # fn sample() -> Vec<u8> { std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden/text-std14.pdf")).unwrap() }
/// use laminapdf_model::UserSpaceRect;
/// use laminapdf_ops::{Document, RedactArea, redaction_selection};
///
/// let doc = Document::open(sample(), Default::default())?;
/// let page = doc.pages()?.get(0).map(|p| p.id().clone()).ok_or("no page")?;
/// let whole_page = RedactArea::area(UserSpaceRect::from_corners(0.0, 0.0, 1000.0, 1000.0));
/// let selection = redaction_selection(&doc, &page, &[whole_page])?;
/// assert!(!selection.glyphs.is_empty());
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// `unknown-page`; `limit-exceeded` and the page's reading errors.
///
/// Added in 0.9.0.
pub fn redaction_selection(
    doc: &laminapdf_model::Document,
    page: &PageId,
    areas: &[RedactArea],
) -> Result<RedactSelection> {
    let pages = doc.pages()?;
    let model_page = pages.by_id(page).ok_or_else(|| Error::UnknownPage(page.clone()))?;
    let frame = model_page.frame()?;
    let text = TextExtractor::new().page(doc, &model_page)?;
    drop(pages);
    Ok(Selector::new(&text, &frame).select(areas, language(doc)?.as_deref()))
}

/// A page's glyphs and lines ready for selection.
struct Selector<'a> {
    text: &'a PageText,
    frame: &'a PageFrame,
    glyphs: Vec<GlyphIn>,
    lines: Vec<std::ops::Range<usize>>,
}

impl<'a> Selector<'a> {
    fn new(text: &'a PageText, frame: &'a PageFrame) -> Self {
        let quad = |q: &laminapdf_text::Quad| q.map(|p| (p.x.get(), p.y.get()));
        let glyphs = text
            .glyphs
            .iter()
            .map(|g| GlyphIn {
                quad: quad(&g.quad),
                ink: g.ink.as_ref().map(quad),
                invisible: g.invisible,
                text: g.text.clone(),
                size: g.size,
            })
            .collect();
        let lines = text.text_lines().into_iter().map(|l| l.glyphs).collect();
        Self {
            text,
            frame,
            glyphs,
            lines,
        }
    }

    /// A page-space quad in user space, in `/QuadPoints` order (its corners are the baseline's
    /// start and end, then the top's end and start).
    fn user(&self, [base_start, base_end, top_end, top_start]: Quad) -> [UserSpacePoint; 4] {
        let to_user = |(x, y): P| self.frame.to_user_space(laminapdf_model::PointPt::from_points(x, y));
        [
            to_user(top_start),
            to_user(top_end),
            to_user(base_start),
            to_user(base_end),
        ]
    }

    fn page_quad(&self, q: &[UserSpacePoint; 4]) -> Quad {
        // `/QuadPoints` order is upper left, upper right, lower left, lower right: walk it
        // round as lower left, lower right, upper right, upper left.
        let [ul, ur, ll, lr] = q.map(|p| {
            let p = self.frame.to_page(p);
            (p.x.get(), p.y.get())
        });
        [ll, lr, ur, ul]
    }

    fn select(&self, areas: &[RedactArea], language: Option<&str>) -> RedactSelection {
        let marks: Vec<(Quad, bool)> = areas
            .iter()
            .flat_map(|a| {
                let is_area = matches!(a, RedactArea::Area { .. });
                a.quads().into_iter().map(move |q| (q, is_area))
            })
            .map(|(q, is_area)| (self.page_quad(&crate::annot::geom::acrobat_order(q)), is_area))
            .collect();
        let quads: Vec<Quad> = marks.iter().map(|(q, _)| *q).collect();
        let taken = select(&self.glyphs, &self.lines, &quads);
        let found = stretches(&self.glyphs, &self.lines, &taken);

        let mut selection = RedactSelection::default();
        let mut position = vec![0_usize; self.glyphs.len()];
        for (index, glyph) in self.text.glyphs.iter().enumerate() {
            if taken.get(index).copied().unwrap_or(false) {
                if let Some(slot) = position.get_mut(index) {
                    *slot = selection.glyphs.len();
                }
                let page_quad = self.glyphs.get(index).map_or([(0.0, 0.0); 4], |g| g.quad);
                selection.glyphs.push(SelectedGlyph {
                    index,
                    show: glyph.show,
                    quad: self.user(page_quad),
                    invisible: glyph.invisible,
                });
            }
        }
        let mut text_boxes: Vec<[f64; 4]> = Vec::new();
        for stretch in &found {
            let members = self.glyphs.get(stretch.glyphs.clone()).unwrap_or_default();
            let Some(cover) = covers(members) else { continue };
            let right_to_left = stretch.text.chars().any(is_right_to_left);
            let snap = (!stretch.invisible).then(|| snapped(members, right_to_left)).flatten();
            if !stretch.invisible {
                text_boxes.push(box_of(&cover));
            }
            let first = position.get(stretch.glyphs.start).copied().unwrap_or(0);
            selection.stretches.push(RedactStretch {
                glyphs: first..first + stretch.glyphs.len(),
                text: stretch.text.clone(),
                covers: self.user(cover),
                snapped: snap.map(|q| self.user(q)),
                invisible: stretch.invisible,
            });
        }
        // An area keeps its box where it covers no text; a text mark that took no visible text
        // keeps its quads, so whatever is under it is still blanked.
        let visible_taken = |q: &Quad| {
            self.glyphs
                .iter()
                .zip(&taken)
                .any(|(g, t)| *t && !g.invisible && geometry::overlaps(&g.quad, q))
        };
        for (quad, is_area) in &marks {
            if *is_area {
                for piece in subtract(box_of(quad), &text_boxes) {
                    selection.areas.push(self.user(rect_quad(piece)));
                }
            } else if !visible_taken(quad) {
                selection.areas.push(self.user(*quad));
            }
        }
        let has_ocr = self.glyphs.iter().any(|g| g.invisible);
        let area_took_nothing = marks
            .iter()
            .any(|(q, is_area)| *is_area && !self.glyphs.iter().zip(&taken).any(|(g, t)| *t && g.meets_loosely(q)));
        if has_ocr && area_took_nothing {
            selection.warnings.push(SelectionWarning::OcrMayNotLineUp);
        }
        selection.terms = terms::terms(
            found.iter().filter(|s| !s.text.is_empty()).map(|s| s.text.as_str()),
            language,
        );
        selection
    }
}

impl GlyphIn {
    /// Whether the glyph's quad, grown by the OCR tolerance, meets `q`.
    fn meets_loosely(&self, q: &Quad) -> bool {
        geometry::overlaps(&geometry::grown(&self.quad, select::OCR_TOLERANCE), q)
    }
}

/// How a mark stands in review.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MarkReview {
    /// No `Accepted` or `Rejected` state is the latest: a new mark, one another tool made, or
    /// one whose state was cleared.
    ToReview,
    /// Accepted: applying removes what is under it.
    Accepted,
    /// Rejected: applying leaves it as it is.
    Rejected,
}

/// A redaction mark as the review list shows it.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RedactMark {
    /// The annotation.
    pub id: AnnotId,
    /// Its page.
    pub page: PageId,
    /// The page's position, from 0.
    pub page_index: usize,
    /// What it covers and how it will look.
    pub mark: Redact,
    /// Its latest review state.
    pub review: MarkReview,
    /// `/T`: who marked it.
    pub author: Option<String>,
    /// The text under it now, as [`redaction_selection`] takes it, stretches joined by a space;
    /// empty when it covers no text.
    pub text: String,
    /// Whether it meets a signature field's widget: applying it removes the signature's
    /// appearance.
    pub touches_signature: bool,
    /// Whether it carries an `/RO` overlay from another tool, which applying ignores (it draws
    /// the overlay from `/IC` and `/OverlayText`).
    pub has_overlay_form: bool,
}

/// The document's redaction marks in page order, each with its review state and the text under
/// it now (E12 plan §2). A mark another tool made, with no review state, is
/// [`MarkReview::ToReview`]; one whose keys give no area is left out.
///
/// # Errors
/// The document's reading errors, and those of [`redaction_selection`].
///
/// Added in 0.9.0.
pub fn redaction_marks(doc: &laminapdf_model::Document) -> Result<Vec<RedactMark>> {
    let language = language(doc)?;
    let pages = doc.pages()?;
    let mut out = Vec::new();
    let mut cache: Option<(usize, PageText, PageFrame)> = None;
    for thread in doc.comment_threads()? {
        if thread.comment.subtype != AnnotSubtype::Redact {
            continue;
        }
        let Some(object) = thread.comment.id.as_lamina_id().obj_ref() else {
            continue;
        };
        let Some(dict) = crate::annot::object_dict(doc, object)? else {
            continue;
        };
        let Some(mark) = Redact::read(&dict) else { continue };
        let review = match thread
            .latest_state(&StateModel::Review)
            .and_then(|a| a.state.as_ref())
            .map(|s| s.state.as_str())
        {
            Some("Accepted") => MarkReview::Accepted,
            Some("Rejected") => MarkReview::Rejected,
            _ => MarkReview::ToReview,
        };
        let Some(page) = pages.get(thread.page_index) else {
            continue;
        };
        if cache.as_ref().is_none_or(|(i, _, _)| *i != thread.page_index) {
            let text = TextExtractor::new().page(doc, &page)?;
            cache = Some((thread.page_index, text, page.frame()?));
        }
        let Some((_, text, frame)) = cache.as_ref() else {
            continue;
        };
        let selection = Selector::new(text, frame).select(std::slice::from_ref(&mark.area), language.as_deref());
        let words: Vec<&str> = selection.stretches.iter().map(|s| s.text.as_str()).collect();
        out.push(RedactMark {
            id: thread.comment.id.clone(),
            page: thread.page.clone(),
            page_index: thread.page_index,
            text: words.join(" "),
            touches_signature: touches_signature(doc, &page, &mark.area)?,
            has_overlay_form: dict.get("RO").is_some(),
            author: thread.comment.author.clone(),
            mark,
            review,
        });
    }
    Ok(out)
}

/// Whether `area` meets the widget of a signature field on `page`.
fn touches_signature(
    doc: &laminapdf_model::Document,
    page: &laminapdf_model::Page<'_>,
    area: &RedactArea,
) -> Result<bool> {
    let quads: Vec<Quad> = area
        .quads()
        .iter()
        .map(|q| q.map(|p| (p.x, p.y)))
        .map(|[ul, ur, ll, lr]| [ll, lr, ur, ul])
        .collect();
    for annot in doc.annotations(page)? {
        if annot.subtype != AnnotSubtype::Widget {
            continue;
        }
        let Some(rect) = annot.rect else { continue };
        let Some(object) = annot.id.as_lamina_id().obj_ref() else {
            continue;
        };
        if !is_signature(doc, object)? {
            continue;
        }
        let widget = rect_quad([rect.x0, rect.y0, rect.x1, rect.y1]);
        if quads.iter().any(|q| geometry::overlaps(q, &widget)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the widget `object` belongs to a signature field: `/FT /Sig` on it or a parent.
fn is_signature(doc: &laminapdf_model::Document, object: ObjRef) -> Result<bool> {
    let mut next = Some(object);
    let mut depth = 0;
    while let Some(r) = next {
        let Some(dict) = crate::annot::object_dict(doc, r)? else {
            return Ok(false);
        };
        if let Some(ft) = dict.get_name("FT") {
            return Ok(ft == b"Sig");
        }
        depth += 1;
        if depth > doc.cos().limits().max_nesting_depth() {
            return Ok(false);
        }
        next = dict.get("Parent").and_then(Object::as_ref);
    }
    Ok(false)
}

/// The document's language (`/Lang` in the catalog), for the stopwords.
fn language(doc: &laminapdf_model::Document) -> Result<Option<String>> {
    Ok(match doc.catalog()?.get("Lang") {
        Some(Object::String(s)) => Some(laminapdf_syntax::text::decode_text_string(&s.bytes)),
        _ => None,
    })
}
