//! The wire types of E7h's edits to vector objects (E7 plan §2.1): a path's outline, and how
//! an object's fill, stroke and line are set. `laminapdf-content` does the rewriting; these
//! carry the edit over the wire and check it first.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{
    ContentObjectId, ContentObjectKind, ContentOps, ContentOwner, PageContentWriter, PaintChange, PaintColour,
    ResourceName, VectorPath, VectorSegment,
};
use laminapdf_model::{Matrix, PageFrame, PointPt};
use laminapdf_syntax::{Dict, Object, Stream};
use serde::{Deserialize, Serialize};

use super::{ContentEdit, INVALID_OUTLINE};
use crate::added::StrokeDash;
use crate::annot::AnnotColor;
use crate::error::{Error, Result};

/// The most steps an outline may have, as many as a polygon added with `AddShape` may have
/// points, times the segments a curve adds.
const MAX_STEPS: usize = 40_000;

/// The shortest a dash may be per unit of line width, in points.
const MIN_DASH_UNIT: f64 = 0.25;

/// A path's outline in page space ([ADR 0027]): steps that draw it, in order, the first of
/// which is a `move`.
///
/// On the wire: `{ "steps": [{ "move": [10, 20] }, { "line": [90, 20] }, { "curve": [90, 50, 70, 80, 50, 80] }, "close"] }`,
/// each point a pair `[x, y]` in points from the page's top left, and each curve its two
/// control points and its end.
///
/// [ADR 0027]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0027-coordinates-units-and-page-indexing.md
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct PathOutline {
    /// The steps.
    pub steps: Vec<PathStep>,
}

impl PathOutline {
    /// The outline of `steps`.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn new(steps: Vec<PathStep>) -> Self {
        Self { steps }
    }

    /// The path this outline draws, or `None` when it has fewer than two steps, more than the
    /// limit, doesn't start with a `move` or holds a number that isn't finite.
    pub(crate) fn to_path(&self) -> Option<VectorPath> {
        if self.steps.len() < 2 || self.steps.len() > MAX_STEPS {
            return None;
        }
        let at = |[x, y]: [f64; 2]| PointPt::from_points(x, y);
        let segments = self
            .steps
            .iter()
            .map(|step| match *step {
                PathStep::Move(p) => VectorSegment::MoveTo(at(p)),
                PathStep::Line(p) => VectorSegment::LineTo(at(p)),
                PathStep::Curve([x1, y1, x2, y2, x, y]) => VectorSegment::CurveTo {
                    c1: at([x1, y1]),
                    c2: at([x2, y2]),
                    to: at([x, y]),
                },
                PathStep::Close => VectorSegment::Close,
            })
            .collect();
        VectorPath::new(segments)
    }
}

impl From<&VectorPath> for PathOutline {
    fn from(path: &VectorPath) -> Self {
        let pair = |p: PointPt| [p.x.get(), p.y.get()];
        let steps = path
            .segments()
            .iter()
            .map(|segment| match *segment {
                VectorSegment::MoveTo(p) => PathStep::Move(pair(p)),
                VectorSegment::LineTo(p) => PathStep::Line(pair(p)),
                VectorSegment::CurveTo { c1, c2, to } => {
                    let [x1, y1] = pair(c1);
                    let [x2, y2] = pair(c2);
                    let [x, y] = pair(to);
                    PathStep::Curve([x1, y1, x2, y2, x, y])
                }
                VectorSegment::Close => PathStep::Close,
                // `VectorSegment` is `non_exhaustive`; every segment it has today is named above, and
                // one added later must be named here before it can be read.
                _ => unreachable!("a path segment this crate does not name"),
            })
            .collect();
        Self { steps }
    }
}

/// One step of an [`PathOutline`].
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum PathStep {
    /// Starts a subpath at `[x, y]`.
    Move([f64; 2]),
    /// A straight line to `[x, y]`.
    Line([f64; 2]),
    /// A cubic Bézier curve: the control points `[x1, y1]` and `[x2, y2]`, then the end
    /// `[x, y]`.
    Curve([f64; 6]),
    /// A line back to the start of the subpath.
    Close,
}

/// What a fill or a stroke is set to: `"none"` takes it away, `{ "colour": [r, g, b] }` (gray,
/// RGB or CMYK components from 0 to 1) paints with the colour.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum PaintSetting {
    /// Nothing is painted.
    None,
    /// Painted in this colour.
    Colour(AnnotColor),
}

impl PaintSetting {
    fn to_colour(self) -> Option<PaintColour> {
        match self {
            Self::None => None,
            Self::Colour(AnnotColor::Gray(g)) => Some(PaintColour::Gray(g)),
            Self::Colour(AnnotColor::Rgb(r, g, b)) => Some(PaintColour::Rgb(r, g, b)),
            Self::Colour(AnnotColor::Cmyk(c, m, y, k)) => Some(PaintColour::Cmyk(c, m, y, k)),
        }
    }

    /// Whether every component of the colour is from 0 to 1.
    fn is_valid(self) -> bool {
        match self {
            Self::None => true,
            Self::Colour(colour) => colour
                .components()
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c)),
        }
    }
}

/// How an object's line is drawn: any field left out keeps what the object has.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct LineSetting {
    /// The width in points, from 0 (the thinnest line the device draws) to 144.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub width: Option<f64>,
    /// Solid, dashed or dotted, drawn as `AddShape` draws them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub dash: Option<StrokeDash>,
}

impl LineSetting {
    /// The widest line a change may set, in points.
    const MAX_WIDTH: f64 = 144.0;

    /// A setting that changes nothing yet.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            width: None,
            dash: None,
        }
    }

    /// The setting with the line's `width` in points.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn with_width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self
    }

    /// The setting with the line solid, dashed or dotted.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn with_dash(mut self, dash: StrokeDash) -> Self {
        self.dash = Some(dash);
        self
    }

    fn is_valid(&self) -> bool {
        self.width
            .is_none_or(|w| w.is_finite() && (0.0..=Self::MAX_WIDTH).contains(&w))
    }
}

/// The paint change for `fill`, `stroke` and `line`, where `current_width` is the line width
/// the object has, in page points (a dash pattern is as long as the line is wide).
pub(crate) fn paint_change(
    fill: Option<PaintSetting>,
    stroke: Option<PaintSetting>,
    line: Option<LineSetting>,
    current_width: f64,
) -> PaintChange {
    let mut change = PaintChange::default();
    if let Some(fill) = fill {
        change = change.with_fill(fill.to_colour());
    }
    if let Some(stroke) = stroke {
        change = change.with_stroke(stroke.to_colour());
    }
    let Some(line) = line else {
        return change;
    };
    if let Some(width) = line.width {
        change = change.with_line_width(width);
    }
    // A hairline still needs dashes a device can see: an all-zero dash array is invalid.
    let unit = line.width.unwrap_or(current_width).max(MIN_DASH_UNIT);
    match line.dash {
        Some(StrokeDash::Dashed) => change.with_dash(vec![3.0 * unit, 3.0 * unit]),
        Some(StrokeDash::Dotted) => change.with_round_caps(true).with_dash(vec![0.0, 2.0 * unit]),
        Some(_) => change.with_round_caps(false).with_dash(Vec::new()),
        None => change,
    }
}

/// Whether the settings of a `SetPaint` are usable: something is set, colours are in range and
/// the width is.
pub(crate) fn paint_is_valid(
    fill: Option<PaintSetting>,
    stroke: Option<PaintSetting>,
    line: Option<LineSetting>,
) -> bool {
    let sets_something =
        fill.is_some() || stroke.is_some() || line.is_some_and(|l| l.width.is_some() || l.dash.is_some());
    sets_something
        && fill.is_none_or(PaintSetting::is_valid)
        && stroke.is_none_or(PaintSetting::is_valid)
        && line.is_none_or(|l| l.is_valid())
}

/// The images the page draws under `names` that have a `/SMask` or a `/Mask`, each as a copy of
/// the stream without them, by the name the page draws it under.
///
/// A copy, not a change, so another page that draws the original keeps its mask. The copy's data
/// is the original's bytes as stored, so no pixel is decoded or encoded again.
pub(crate) fn unmasked_copies(
    doc: &laminapdf_model::Document,
    page: &laminapdf_cos::Page,
    names: &BTreeSet<ResourceName>,
) -> Result<BTreeMap<ResourceName, Stream>> {
    let mut copies = BTreeMap::new();
    let Some(xobjects) = page.resources_dict().and_then(|r| r.get("XObject")) else {
        return Ok(copies);
    };
    let xobjects = doc.deref(xobjects)?;
    let Some(xobjects) = xobjects.as_dict() else {
        return Ok(copies);
    };
    for name in names.iter().filter(|n| n.category == "XObject") {
        let Some(reference) = xobjects.get(&String::from_utf8_lossy(name.name.as_bytes())) else {
            continue;
        };
        let image = doc.deref(reference)?;
        let Object::Stream(stream) = &*image else {
            continue;
        };
        if stream.dict.contains_key("SMask") || stream.dict.contains_key("Mask") {
            let mut dict = stream.dict.clone();
            dict.remove("SMask");
            dict.remove("Mask");
            copies.insert(name.clone(), Stream::new(dict, stream.data.clone()));
        }
    }
    Ok(copies)
}

/// Applies `EditPath`, `SetPaint` or `SetClip` to the object `id` of `ir`.
///
/// # Errors
/// [`Error::InvalidOp`] for an outline that isn't one or a clip to release that isn't there;
/// [`Error::ContentNotEditable`] for an object the edit can't be made on.
pub(super) fn apply_outline_edit(
    ir: &mut ContentOps,
    edit: &ContentEdit,
    id: ContentObjectId,
    frame: &PageFrame,
) -> Result<()> {
    let refused = |reason| Error::ContentNotEditable { reason };
    match edit {
        ContentEdit::EditPath { path, .. } => {
            let path = path.to_path().ok_or(Error::InvalidOp(INVALID_OUTLINE))?;
            ir.edit_path(id, &path, frame).map_err(refused)
        }
        ContentEdit::SetPaint { fill, stroke, line, .. } => {
            let width = ir.paint(id, frame).map_err(refused)?.line_width;
            let change = paint_change(*fill, *stroke, *line, width);
            ir.set_paint(id, &change, frame).map_err(refused)
        }
        ContentEdit::SetClip { clip: Some(clip), .. } => {
            let clip = clip.to_path().ok_or(Error::InvalidOp(INVALID_OUTLINE))?;
            // A clipping path is its own clip: its points change and its `W` stays.
            if ir.clipping_objects(id) == [id] {
                ir.edit_path(id, &clip, frame).map_err(refused)
            } else {
                ir.set_clip(id, &clip, frame).map_err(refused)
            }
        }
        ContentEdit::SetClip { clip: None, .. } => {
            let clips = ir.clipping_objects(id);
            if clips.is_empty() {
                return Err(Error::InvalidOp(
                    "setClip has no clip to release: nothing clips the object",
                ));
            }
            ir.release_clips(&clips).map_err(refused)
        }
        _ => Ok(()),
    }
}

/// What a `RemoveMask` edit works with: the page's content, the writer that registers the new
/// resources, the images already copied without their masks, and the resources to prune.
pub(super) struct MaskRemoval<'a, 'd> {
    pub(super) ir: &'a mut ContentOps,
    pub(super) writer: &'a mut PageContentWriter<'d>,
    pub(super) unmasked: &'a BTreeMap<ResourceName, Stream>,
    pub(super) dropped: &'a mut BTreeSet<ResourceName>,
}

impl MaskRemoval<'_, '_> {
    /// Draws the object `id`, of `kind`, without its masks: the soft mask of its graphics state
    /// and, for an image, its own `/SMask` and `/Mask`.
    ///
    /// # Errors
    /// [`Error::InvalidOp`] when the object has no mask; [`Error::ContentNotEditable`] when it
    /// can't be edited.
    pub(super) fn remove(&mut self, id: ContentObjectId, kind: Option<ContentObjectKind>) -> Result<()> {
        let refused = |reason| Error::ContentNotEditable { reason };
        let mut released = false;
        if self.ir.has_soft_mask(id) {
            let none = Object::Dict(Dict::from_iter([
                ("Type", Object::Name("ExtGState".into())),
                ("SMask", Object::Name("None".into())),
            ]));
            let name = self.writer.add_extgstate(none)?;
            self.ir.set_no_soft_mask(id, name).map_err(refused)?;
            released = true;
        }
        let drawn = self.ir.object_resource_names(id);
        if kind == Some(ContentObjectKind::Image)
            && let Some(copy) = drawn.iter().find_map(|name| self.unmasked.get(name))
        {
            let image = self.writer.cos().create(Object::Stream(copy.clone()))?;
            let name = self.writer.add_image(image)?;
            self.dropped.extend(drawn);
            self.ir.replace_image(id, name, &Matrix::IDENTITY).map_err(refused)?;
            released = true;
        }
        if released {
            Ok(())
        } else {
            Err(Error::InvalidOp("removeMask names an object with no mask"))
        }
    }
}

/// Whether the image `id` draws has a `/SMask` or a `/Mask` of its own.
///
/// Added in 0.8.0.
pub fn image_has_mask(doc: &laminapdf_model::Document, ir: &ContentOps, id: ContentObjectId) -> bool {
    let ContentOwner::Page(page) = ir.owner() else {
        return false;
    };
    let Ok(pages) = doc.pages() else {
        return false;
    };
    let Some(page) = pages.by_id(page) else {
        return false;
    };
    let Some(xobjects) = page.cos().resources_dict().and_then(|r| r.get("XObject")) else {
        return false;
    };
    let Ok(xobjects) = doc.deref(xobjects) else {
        return false;
    };
    let Some(xobjects) = xobjects.as_dict() else {
        return false;
    };
    ir.object_resource_names(id)
        .iter()
        .filter(|n| n.category == "XObject")
        .filter_map(|n| xobjects.get(&String::from_utf8_lossy(n.name.as_bytes())))
        .filter_map(|r| doc.deref(r).ok())
        .any(|o| matches!(&*o, Object::Stream(s) if s.dict.contains_key("SMask") || s.dict.contains_key("Mask")))
}
