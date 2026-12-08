//! The objects a page draws, for an editor to select and change (ADR 0022):
//! [`Document::content_objects`], [`Document::hit_test`] and [`Document::hit_test_rect`].
//! [`EditContent`](crate::EditContent) changes them.

use laminapdf_content::{Brush, ContentObjectKind, ContentOps, ContentOwner, NotEditable, PaintColour};
use laminapdf_model::{PointPt, RectPt};
use laminapdf_ops::{
    AnnotColor, ContentTextRun, EditText, ObjectRef, PageReading, PaintSetting, PathOutline, ReplaceText,
    TextEditReport,
};

use crate::{Document, Error, Result};

/// One object a page draws, in the order the page paints them (later ones over earlier ones).
///
/// Added in 0.5.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PageObject {
    /// Its lasting name, which [`ContentEdit`](crate::ContentEdit)s take.
    pub object: ObjectRef,
    /// What it draws.
    pub kind: ContentObjectKind,
    /// Its bounding box in page space ([ADR 0027]), before clipping; `None` when it draws
    /// nothing.
    ///
    /// [ADR 0027]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0027-coordinates-units-and-page-indexing.md
    pub bounds: Option<RectPt>,
    /// Why it can't be moved, deleted or reordered, or `None` when it can: an editor shows it
    /// read-only, with this reason.
    pub read_only: Option<NotEditable>,
    /// The alternative text (`/Alt`) of the `Figure` structure element the object belongs to,
    /// as [`SetAlt`](crate::SetAlt) would replace it; `None` when the file isn't tagged, no
    /// figure owns the object (or more than one does) or its figure has no text. Several objects
    /// of one figure report the same text.
    ///
    /// Added in 0.7.0.
    pub alt: Option<String>,
    /// Whether a clipping path clips the object: `SetClip` with no clip releases it. A clipping
    /// path itself reports `true`.
    ///
    /// Added in 0.8.0.
    pub clipped: bool,
    /// Whether the object draws under a mask: the soft mask of its graphics state or, for an
    /// image, its own `/SMask` or `/Mask`. `RemoveMask` takes it off.
    ///
    /// Added in 0.8.0.
    pub masked: bool,
}

/// A path as an editor shows it for editing: its points and how it paints ([`Document::path_details`]).
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PathDetails {
    /// The path's outline in page space.
    pub path: PathOutline,
    /// The fill; `None` when it is not a device colour (a pattern or an ICC-based colour).
    pub fill: Option<PaintSetting>,
    /// The stroke, as the fill.
    pub stroke: Option<PaintSetting>,
    /// The line's width in page points.
    pub line_width: f64,
    /// The dash lengths in page points; empty for a solid line.
    pub dash: Vec<f64>,
}

impl Document {
    /// The objects page `index` (0-based) draws, in painting order: paths, text objects,
    /// images, forms and shadings, each with its name for an edit, its box and whether it can
    /// be moved. With the `extract` feature, a text object's box is as wide as its glyphs;
    /// without it, a text object has the height of its font but no width.
    ///
    /// ```
    /// # use laminapdf::{Document, OpenOptions};
    /// # let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden/examples/hello.pdf"))?;
    /// let doc = Document::open_bytes(bytes, OpenOptions::default())?;
    /// for object in doc.content_objects(0)? {
    ///     println!("{:?} at {:?}", object.kind, object.bounds);
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// `page-index-out-of-range`; errors reading the page's content, and limits it exceeds.
    ///
    /// Added in 0.5.0.
    pub fn content_objects(&self, index: u32) -> Result<Vec<PageObject>> {
        self.with_reading(index, |reading| {
            let ir = reading.content();
            let mut alts = laminapdf_ops::figure_alts(self.ops(), reading.page(), ir)?;
            Ok(ir
                .objects()
                .iter()
                .filter_map(|object| {
                    let name = ir.reference(object.id())?;
                    let alt = alts
                        .iter()
                        .position(|(id, _)| *id == object.id())
                        .map(|i| alts.swap_remove(i).1);
                    Some(PageObject {
                        object: ObjectRef::from(&name),
                        kind: object.kind(),
                        bounds: object.bounds(),
                        read_only: ir.edit_refusal(object.id()),
                        alt,
                        clipped: !ir.clipping_objects(object.id()).is_empty(),
                        masked: self.is_masked(ir, object),
                    })
                })
                .collect())
        })
    }

    /// The points and the paint of the path `object` on page `index` (0-based), for an editor to
    /// show its edit points and inspector. `EditPath` and `SetPaint` change them.
    ///
    /// ```
    /// # use laminapdf::{Document, OpenOptions};
    /// # let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden/examples/hello.pdf"))?;
    /// let doc = Document::open_bytes(bytes, OpenOptions::default())?;
    /// for object in doc.content_objects(0)?.iter().filter(|o| o.kind == laminapdf::ContentObjectKind::Path) {
    ///     let details = doc.path_details(0, object.object)?;
    ///     println!("{} steps, stroke {:?}", details.path.steps.len(), details.stroke);
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// As [`Document::content_objects`]; `content-object-stale` when `object` is not on the
    /// page as it is; `content-not-editable` when it is not a path.
    ///
    /// Added in 0.8.0.
    pub fn path_details(&self, index: u32, object: ObjectRef) -> Result<PathDetails> {
        // The frame is the page's as it is now; the reading holds only what its content draws.
        let (page, frame) = self.with_page(index, |p| Ok((p.id().clone(), p.frame()?)))?;
        self.with_reading_of(&page, |reading| {
            let ir = reading.content();
            let reference = laminapdf_content::ContentObjectRef {
                owner: ContentOwner::Page(reading.page().clone()),
                ordinal: object.ordinal,
                hash: object.hash,
            };
            let id = ir.find(&reference).ok_or(laminapdf_ops::Error::ContentObjectStale {
                ordinal: object.ordinal,
            })?;
            let not_editable = |reason| Error::from(laminapdf_ops::Error::ContentNotEditable { reason });
            let path = ir.path(id, &frame).map_err(not_editable)?;
            let paint = ir.paint(id, &frame).map_err(not_editable)?;
            Ok(PathDetails {
                path: PathOutline::from(&path),
                fill: setting(paint.fill),
                stroke: setting(paint.stroke),
                line_width: paint.line_width,
                dash: paint.dash,
            })
        })
    }

    /// Whether the object draws under a mask: its graphics state's soft mask or, for an image,
    /// its own `/SMask` or `/Mask`.
    fn is_masked(&self, ir: &ContentOps, object: &laminapdf_content::ContentObject) -> bool {
        ir.has_soft_mask(object.id())
            || (object.kind() == ContentObjectKind::Image && laminapdf_ops::image_has_mask(self.ops(), ir, object.id()))
    }

    /// The objects of page `index` whose box holds `at`, or comes within 2 points of it,
    /// topmost first.
    ///
    /// # Errors
    /// As [`Document::content_objects`].
    ///
    /// Added in 0.5.0.
    pub fn hit_test(&self, index: u32, at: PointPt) -> Result<Vec<ObjectRef>> {
        self.with_reading(index, |reading| {
            let ir = reading.content();
            Ok(names(ir, ir.hit_test(at)))
        })
    }

    /// The objects of page `index` whose box meets `rect`, topmost first.
    ///
    /// # Errors
    /// As [`Document::content_objects`].
    ///
    /// Added in 0.5.0.
    pub fn hit_test_rect(&self, index: u32, rect: &RectPt) -> Result<Vec<ObjectRef>> {
        self.with_reading(index, |reading| {
            let ir = reading.content();
            Ok(names(ir, ir.hit_test_rect(rect)))
        })
    }

    /// The runs of text page `index` (0-based) shows, in the order the page draws them: each
    /// with its name for an [`EditText`](crate::EditText), its text, box, font, line and, when
    /// it can't be edited, why. A run is the glyphs one show operator draws in one font and size
    /// on one baseline (and one marked-content sequence on a tagged page). Text inside a form
    /// isn't listed.
    ///
    /// # Errors
    /// As [`Document::content_objects`]; errors reading the page's fonts.
    ///
    /// Added in 0.5.0.
    pub fn text_runs(&self, index: u32) -> Result<Vec<ContentTextRun>> {
        self.with_reading(index, |reading| Ok(reading.text_runs(self.ops())?))
    }

    /// What [`EditText`] would do, without doing it: the characters the run's font can't draw,
    /// the font each would be drawn in and how much wider the line would grow. An editor shows
    /// this before it commits the edit, so a font is never changed silently. The fonts the op
    /// names (`fonts`) that are given by their bytes must have been added with
    /// [`Document::add_blob`].
    ///
    /// # Errors
    /// As applying the op: `unknown-page`, `content-object-stale`, `content-not-editable`,
    /// `missing-glyph`, `unknown-blob`.
    ///
    /// Added in 0.7.0.
    pub fn plan_edit_text(&self, op: &EditText) -> Result<TextEditReport> {
        let doc = self.ops();
        self.with_reading_of(&op.page, |reading| Ok(reading.plan_edit_text(doc, op, doc.blobs())?))
    }

    /// What each match of a [`ReplaceText`] would do, without doing it: for every edit, in the
    /// op's order, its [`TextEditReport`] or the error that makes it a match to skip
    /// (`content-not-editable`, `missing-glyph`, `content-object-stale`, …). Each match is judged
    /// alone in the document as it is. A search-and-replace shows this before it commits, then
    /// sends the op with the matches that can be replaced.
    ///
    /// # Errors
    /// `unknown-blob` for a font the op names by its bytes that was not added with
    /// [`Document::add_blob`].
    ///
    /// Added in 0.8.0.
    pub fn plan_replace_text(&self, op: &ReplaceText) -> Result<Vec<Result<TextEditReport>>> {
        let doc = self.ops();
        Ok(laminapdf_ops::plan_replace_text(doc, op, doc.blobs())
            .into_iter()
            .map(|plan| plan.outcome.map_err(Error::from))
            .collect())
    }

    /// Runs `use_reading` over page `index` as read for editing: interpreted once, then kept
    /// until an edit touches the page.
    fn with_reading<T>(&self, index: u32, use_reading: impl FnOnce(&mut PageReading) -> Result<T>) -> Result<T> {
        self.with_reading_of(&self.page_id(index)?, use_reading)
    }

    /// As [`Document::with_reading`], for the page `page` names. The kept readings stay borrowed
    /// while `use_reading` runs, so it must not read the document through them again.
    fn with_reading_of<T>(
        &self,
        page: &laminapdf_model::PageId,
        use_reading: impl FnOnce(&mut PageReading) -> Result<T>,
    ) -> Result<T> {
        let doc = self.ops();
        self.readings
            .borrow_mut()
            .kept_or_read(page, || Ok(PageReading::read(doc, page)?), use_reading)
    }

    /// The [`PageId`](laminapdf_model::PageId) of page `index`.
    fn page_id(&self, index: u32) -> Result<laminapdf_model::PageId> {
        self.with_page(index, |p| Ok(p.id().clone()))
    }

    /// Runs `read` over page `index`, or fails with `PageIndexOutOfRange`.
    fn with_page<T>(&self, index: u32, read: impl FnOnce(laminapdf_model::Page<'_>) -> Result<T>) -> Result<T> {
        let pages = self.ops().pages()?;
        let page = usize::try_from(index)
            .ok()
            .and_then(|i| pages.get(i))
            .ok_or(Error::PageIndexOutOfRange {
                index,
                count: u32::try_from(pages.len()).unwrap_or(u32::MAX),
            })?;
        read(page)
    }
}

/// What a brush shows, as a paint setting; `None` for a colour that isn't a device colour.
fn setting(brush: Brush) -> Option<PaintSetting> {
    match brush {
        Brush::Unpainted => Some(PaintSetting::None),
        Brush::Colour(PaintColour::Gray(g)) => Some(PaintSetting::Colour(AnnotColor::Gray(g))),
        Brush::Colour(PaintColour::Rgb(r, g, b)) => Some(PaintSetting::Colour(AnnotColor::Rgb(r, g, b))),
        Brush::Colour(PaintColour::Cmyk(c, m, y, k)) => Some(PaintSetting::Colour(AnnotColor::Cmyk(c, m, y, k))),
        _ => None,
    }
}

fn names(ir: &ContentOps, ids: Vec<laminapdf_content::ContentObjectId>) -> Vec<ObjectRef> {
    ids.into_iter()
        .filter_map(|id| ir.reference(id))
        .map(|name| ObjectRef::from(&name))
        .collect()
}
