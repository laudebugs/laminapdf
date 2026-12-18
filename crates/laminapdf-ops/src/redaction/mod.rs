//! Reading redaction marks and what applying them would take (E12 plan §2, §3.1, §4):
//! [`redaction_marks`] lists the `Redact` annotations with their review state and the text
//! under each now, and [`redaction_selection`] says exactly which glyphs a set of marks takes,
//! the boxes they become and the terms they suggest. The preview draws from the selection and
//! applying removes from it, so the two can't disagree.
//!
//! Both read; neither changes the document. What they return holds document text (the marked
//! words), which is the reader's to show and never goes into an op, a log or a report.

#[cfg(laminapdf_unstable_redaction)]
mod apply;
mod geometry;
pub(crate) mod relay;
mod select;
mod terms;

use laminapdf_content::{TextAdvance, TextItem, TextShow, Visitor};
use laminapdf_cos::{ObjRef, Object};
use laminapdf_model::{AnnotId, AnnotSubtype, PageFrame, PageId, StateModel, UserSpacePoint};
use laminapdf_text::{TextExtractor, is_right_to_left};

use crate::annot::{Redact, RedactArea};
use crate::error::{Error, Result};
#[cfg(laminapdf_unstable_redaction)]
pub use apply::ApplyRedactions;
use geometry::{P, Quad, rect_quad, subtract};
use select::{GlyphIn, MarkBox, box_of, covers, select, snapped, stretches};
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
    /// The page shows text the selection couldn't place: a text-showing operator whose font
    /// is missing or can't be read drew no glyph, or a glyph's font can't say where a viewer
    /// draws it or how wide ([`laminapdf_text::Glyph::unplaced`]). What it shows can't be
    /// judged against the marks, so the selection is incomplete: a preview must treat the page
    /// as failed, and applying refuses it (E12 plan §3.1).
    UnreadableText,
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
    let read = Selector::read(doc, &model_page)?;
    drop(pages);
    Ok(read.select(areas, language(doc)?.as_deref()))
}

// How many times a page's text was read for selection, for the test that a review list reads
// each page once.
#[cfg(test)]
thread_local! {
    static PAGES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The text-showing operators of a page in the order they ran, each with whether it showed any
/// bytes: what [`Selector::read`] compares the glyphs with.
#[derive(Default)]
struct Shows(Vec<bool>);

impl Visitor for Shows {
    fn shown_text(&mut self, show: &TextShow<'_>, _: TextAdvance) {
        self.0.push(
            show.items()
                .any(|item| matches!(item, TextItem::Text(bytes) if !bytes.is_empty())),
        );
    }
}

/// How far a mark's corner is taken from the page, in points, before it is held there: far past
/// any page, small enough that areas and crossings stay finite.
const MARK_REACH: f64 = 1.0e7;

/// A page's glyphs and lines ready for selection, read once.
struct Selector {
    frame: PageFrame,
    glyphs: Vec<GlyphIn>,
    /// Each glyph's text-showing operator ([`laminapdf_text::Glyph::show`]).
    shows: Vec<u32>,
    lines: Vec<std::ops::Range<usize>>,
    /// A text-showing operator drew text no glyph stands for.
    unreadable: bool,
}

impl Selector {
    fn read(doc: &laminapdf_model::Document, page: &laminapdf_model::Page<'_>) -> Result<Self> {
        #[cfg(test)]
        PAGES_READ.with(|n| n.set(n.get() + 1));
        let frame = page.frame()?;
        let mut shows = Shows::default();
        let text = TextExtractor::new().page_with(doc, page, &mut shows)?;
        Ok(Self::from_text(frame, &text, &shows))
    }

    /// The selector of a page whose text `text` was read with `shows` watching the same walk:
    /// what [`redaction_selection`] reads, and what applying reads with the content IR's
    /// recorder in the walk too, so both select the same glyphs.
    fn from_text(frame: PageFrame, text: &laminapdf_text::PageText, shows: &Shows) -> Self {
        let quad = |q: &laminapdf_text::Quad| q.map(|p| (p.x.get(), p.y.get()));
        let unit = frame.user_unit();
        let glyphs: Vec<GlyphIn> = text
            .glyphs
            .iter()
            .map(|g| {
                let q = quad(&g.quad);
                GlyphIn {
                    // A vertical font's pen is at the top centre of the glyph, not on a baseline:
                    // there the middle line alone judges a text mark.
                    low_line: (!g.vertical)
                        .then(|| low_line(&frame, g.origin, &q, 0.2 * g.size * unit))
                        .flatten(),
                    quad: q,
                    ink: g.ink.as_ref().map(quad),
                    invisible: g.invisible,
                    text: g.text.clone(),
                    size: g.size,
                }
            })
            .collect();
        // A show with bytes and no glyph drew text the extractor couldn't read (a font missing
        // or not a font); a glyph its font can't place (`Glyph::unplaced`) may be drawn
        // elsewhere, or wider, than its quad says.
        let with_glyphs: std::collections::BTreeSet<u32> = text.glyphs.iter().map(|g| g.show).collect();
        let unreadable =
            text.glyphs.iter().any(|g| g.unplaced)
                || shows.0.iter().enumerate().any(|(index, has_bytes)| {
                    *has_bytes && u32::try_from(index).is_ok_and(|i| !with_glyphs.contains(&i))
                });
        Self {
            frame,
            shows: text.glyphs.iter().map(|g| g.show).collect(),
            lines: text.text_lines().into_iter().map(|l| l.glyphs).collect(),
            glyphs,
            unreadable,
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
        // A corner past the reach (a mark from another tool, or an area as large as a float
        // allows) is held at it, so the box stays finite and still covers the page; one that
        // isn't a number takes the whole reach.
        let held = |v: f64| {
            if v.is_nan() {
                f64::NAN
            } else {
                v.clamp(-MARK_REACH, MARK_REACH)
            }
        };
        let corners = q.map(|p| {
            let p = self.frame.to_page(p);
            (held(p.x.get()), held(p.y.get()))
        });
        if corners.iter().any(|(x, y)| x.is_nan() || y.is_nan()) {
            return rect_quad([-MARK_REACH, -MARK_REACH, MARK_REACH, MARK_REACH]);
        }
        let [ul, ur, ll, lr] = corners;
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
        let boxes: Vec<MarkBox> = marks
            .iter()
            .map(|(quad, is_area)| MarkBox {
                quad: *quad,
                text: !is_area,
            })
            .collect();
        let taken = select(&self.glyphs, &self.lines, &boxes);
        let found = stretches(&self.glyphs, &self.lines, &taken);

        let mut selection = RedactSelection::default();
        let mut position = vec![0_usize; self.glyphs.len()];
        for (index, (glyph, show)) in self.glyphs.iter().zip(&self.shows).enumerate() {
            if taken.get(index).copied().unwrap_or(false) {
                if let Some(slot) = position.get_mut(index) {
                    *slot = selection.glyphs.len();
                }
                selection.glyphs.push(SelectedGlyph {
                    index,
                    show: *show,
                    quad: self.user(glyph.quad),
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
        if self.unreadable {
            selection.warnings.push(SelectionWarning::UnreadableText);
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

/// The line along a glyph `lift` page points above its baseline: from its origin across its
/// width, moved towards its top. `None` for a glyph with no height.
fn low_line(frame: &PageFrame, origin: UserSpacePoint, quad: &Quad, lift: f64) -> Option<(P, P)> {
    let [base_start, base_end, _, top_start] = *quad;
    let up = (top_start.0 - base_start.0, top_start.1 - base_start.1);
    let height = up.0.hypot(up.1);
    if height <= 1e-9 {
        return None;
    }
    let o = frame.to_page(origin);
    let start = (o.x.get() + up.0 / height * lift, o.y.get() + up.1 / height * lift);
    let along = (base_end.0 - base_start.0, base_end.1 - base_start.1);
    Some((start, (start.0 + along.0, start.1 + along.1)))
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
    /// What it takes on its own, as [`redaction_selection`] gives it: the stretches with their
    /// fixed boxes, and the warnings (`UnreadableText` among them).
    pub selection: RedactSelection,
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
    // The marks come page by page, so one page's text is read once for all its marks.
    let mut cache: Option<(usize, Selector)> = None;
    for thread in doc.comment_threads()? {
        // A mark is listed wherever its thread puts it: as the comment, or as a reply or a
        // member of a group another tool made it, so no mark goes unreviewed.
        let members = std::iter::once((thread.page_index, &thread.comment)).chain(
            thread
                .replies
                .iter()
                .chain(&thread.group)
                .map(|m| (m.page_index, &m.annot)),
        );
        let mut found: Vec<(usize, &laminapdf_model::Annot)> =
            members.filter(|(_, a)| a.subtype == AnnotSubtype::Redact).collect();
        found.sort_by_key(|(page, a)| (*page, a.index));
        for (page_index, annot) in found {
            let Some(object) = annot.id.as_lamina_id().obj_ref() else {
                continue;
            };
            let Some(dict) = crate::annot::object_dict(doc, object)? else {
                continue;
            };
            let Some(mark) = Redact::read(&dict) else { continue };
            let review = match thread
                .latest_state_on(&annot.id, &StateModel::Review)
                .and_then(|a| a.state.as_ref())
                .map(|s| s.state.as_str())
            {
                Some("Accepted") => MarkReview::Accepted,
                Some("Rejected") => MarkReview::Rejected,
                _ => MarkReview::ToReview,
            };
            let Some(page) = pages.get(page_index) else {
                continue;
            };
            if cache.as_ref().is_none_or(|(i, _)| *i != page_index) {
                cache = Some((page_index, Selector::read(doc, &page)?));
            }
            let Some((_, selector)) = cache.as_ref() else {
                continue;
            };
            let selection = selector.select(std::slice::from_ref(&mark.area), language.as_deref());
            let words: Vec<&str> = selection.stretches.iter().map(|s| s.text.as_str()).collect();
            out.push(RedactMark {
                id: annot.id.clone(),
                page: page.id().clone(),
                page_index,
                text: words.join(" "),
                touches_signature: touches_signature(doc, &page, &mark.area)?,
                has_overlay_form: dict.get("RO").is_some(),
                author: annot.author.clone(),
                mark,
                review,
                selection,
            });
        }
    }
    out.sort_by_key(|m| m.page_index);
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

#[cfg(test)]
mod tests {
    use laminapdf_test_fixtures::{classic_with_root, stream_body};

    use super::*;

    /// A page of one line of text with `marks` area marks over it, none reviewed.
    fn many_marks(marks: usize) -> laminapdf_model::Document {
        let content = String::from_utf8(stream_body(
            "",
            b"BT /F1 12 Tf 72 700 Td (Case lead: SECRET-text-1 Osei) Tj ET",
        ))
        .unwrap_or_default();
        let annots: Vec<String> = (0..marks).map(|i| format!("{} 0 R", i + 5)).collect();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Annots [{}] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
            annots.join(" ")
        );
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            page,
            content,
        ];
        for i in 0..marks {
            let x = 72.0 + f64::from(u32::try_from(i % 40).unwrap_or(0));
            objects.push(format!(
                "<< /Type /Annot /Subtype /Redact /Rect [{x} 695 {} 712] >>",
                x + 5.0
            ));
        }
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let bytes = classic_with_root(&refs, "");
        laminapdf_model::Document::open(bytes, laminapdf_cos::OpenOptions::default()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn the_review_list_reads_a_page_once_however_many_marks_it_holds() {
        let doc = many_marks(300);
        PAGES_READ.with(|n| n.set(0));
        let marks = redaction_marks(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((marks.len(), PAGES_READ.with(std::cell::Cell::get)), (300, 1));
    }
}
