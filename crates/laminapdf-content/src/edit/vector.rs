//! Edits to the vector objects a page already draws (E7h): the points of a path, its fill,
//! stroke and line, and the clips around an object.
//!
//! Like the other edits ([`super::edits`]), each rewrites only the object it names, through
//! [`ContentOps::replace`]. A path's points are read and written in page space ([ADR 0027]):
//! the object's own transformation, and any `cm` an earlier edit wrapped around it, are
//! applied on the way in and undone on the way out, so the caller never sees them.
//!
//! [ADR 0027]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0027-coordinates-units-and-page-indexing.md

use laminapdf_model::{Matrix, PageFrame, PointPt};
use laminapdf_syntax::Object;

use super::edits::{leaked_state, op};
use super::{ContentObjectId, ContentObjectKind, ContentOp, ContentOps, NotEditable};
use crate::state::{ColorSpace, CurrentColor};

/// The operators that build a path (§8.5.2).
const CONSTRUCTION: [&[u8]; 7] = [b"m", b"l", b"c", b"v", b"y", b"h", b"re"];

/// The operators that end a path by painting it or not (§8.5.3).
const PAINTING: [&[u8]; 9] = [b"S", b"s", b"f", b"F", b"f*", b"B", b"B*", b"b", b"b*"];

/// Whether `op` builds a path.
fn is_construction(op: &ContentOp) -> bool {
    CONSTRUCTION.contains(&&op.keyword[..])
}

/// Whether `op` ends a path: it paints it or, as `n` does, only ends it.
fn is_path_end(op: &ContentOp) -> bool {
    PAINTING.contains(&&op.keyword[..]) || op.keyword[..] == *b"n"
}

/// How the path in `ops` is painted: by its first ending operator, or not at all when it has none.
fn painting_of(ops: &[ContentOp]) -> Painting {
    ops.iter()
        .find(|o| is_path_end(o))
        .map_or_else(|| Painting::of(b"n"), |o| Painting::of(&o.keyword))
}

/// One step of a path, in page space.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum VectorSegment {
    /// Starts a subpath at the point.
    MoveTo(PointPt),
    /// A straight line to the point.
    LineTo(PointPt),
    /// A cubic Bézier curve to `to`, shaped by the control points `c1` and `c2`.
    CurveTo {
        /// The control point near the start.
        c1: PointPt,
        /// The control point near the end.
        c2: PointPt,
        /// Where the curve ends.
        to: PointPt,
    },
    /// Draws a line back to the start of the subpath.
    Close,
}

/// The outline of a vector object: its subpaths, in page space. A rectangle drawn with `re`
/// reads as four corners and a close.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorPath {
    segments: Vec<VectorSegment>,
}

impl VectorPath {
    /// The path of `segments`, or `None` when there are none, the first isn't a
    /// [`VectorSegment::MoveTo`] or a coordinate isn't finite.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn new(segments: Vec<VectorSegment>) -> Option<Self> {
        let starts_with_move = matches!(segments.first(), Some(VectorSegment::MoveTo(_)));
        let finite = segments.iter().all(|segment| segment.points().all(is_finite));
        (starts_with_move && finite).then_some(Self { segments })
    }

    /// The segments, in drawing order.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn segments(&self) -> &[VectorSegment] {
        &self.segments
    }
}

impl VectorSegment {
    /// The points the segment names: where it goes and, for a curve, its control points.
    fn points(&self) -> impl Iterator<Item = PointPt> {
        let points = match *self {
            Self::MoveTo(p) | Self::LineTo(p) => vec![p],
            Self::CurveTo { c1, c2, to } => vec![c1, c2, to],
            Self::Close => Vec::new(),
        };
        points.into_iter()
    }
}

fn is_finite(p: PointPt) -> bool {
    p.x.get().is_finite() && p.y.get().is_finite()
}

/// A colour in a device colour space: the colours a paint change can set without naming a
/// resource.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum PaintColour {
    /// `DeviceGray`, 0 black to 1 white.
    Gray(f64),
    /// `DeviceRGB`.
    Rgb(f64, f64, f64),
    /// `DeviceCMYK`.
    Cmyk(f64, f64, f64, f64),
}

impl PaintColour {
    /// The operator and operands that set this colour for filling or stroking.
    fn set(self, stroke: bool) -> ContentOp {
        let num = Object::number;
        match (self, stroke) {
            (Self::Gray(g), false) => op(b"g", vec![num(g)]),
            (Self::Gray(g), true) => op(b"G", vec![num(g)]),
            (Self::Rgb(r, g, b), false) => op(b"rg", vec![num(r), num(g), num(b)]),
            (Self::Rgb(r, g, b), true) => op(b"RG", vec![num(r), num(g), num(b)]),
            (Self::Cmyk(c, m, y, k), false) => op(b"k", vec![num(c), num(m), num(y), num(k)]),
            (Self::Cmyk(c, m, y, k), true) => op(b"K", vec![num(c), num(m), num(y), num(k)]),
        }
    }

    /// The colour a graphics state holds, when it is a device colour.
    fn of(color: &CurrentColor) -> Option<Self> {
        match (&color.space, color.components.as_slice()) {
            (ColorSpace::DeviceGray, &[g]) => Some(Self::Gray(g)),
            (ColorSpace::DeviceRgb, &[r, g, b]) => Some(Self::Rgb(r, g, b)),
            (ColorSpace::DeviceCmyk, &[c, m, y, k]) => Some(Self::Cmyk(c, m, y, k)),
            _ => None,
        }
    }
}

/// What a fill or a stroke shows.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Brush {
    /// Nothing is painted.
    Unpainted,
    /// A device colour.
    Colour(PaintColour),
    /// A colour of another kind: a pattern, an ICC-based or other named colour space.
    Other,
}

/// How an object paints: what its fill and its stroke show and how its line is drawn, in page
/// points.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ObjectPaint {
    /// The fill.
    pub fill: Brush,
    /// The stroke.
    pub stroke: Brush,
    /// The line's width, in page points.
    pub line_width: f64,
    /// The dash lengths, in page points; empty for a solid line.
    pub dash: Vec<f64>,
}

/// A change to how an object paints. A field left `None` keeps what the object has.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PaintChange {
    /// `Some(None)` takes the fill away; `Some(Some(colour))` fills with the colour.
    pub fill: Option<Option<PaintColour>>,
    /// `Some(None)` takes the stroke away; `Some(Some(colour))` strokes with the colour.
    pub stroke: Option<Option<PaintColour>>,
    /// The line's width, in page points.
    pub line_width: Option<f64>,
    /// The dash lengths, in page points; empty makes the line solid.
    pub dash: Option<Vec<f64>>,
    /// Whether the line ends in round caps (`true`) or butt caps (`false`).
    pub round_caps: Option<bool>,
}

impl PaintChange {
    /// Whether the change sets nothing.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.fill.is_none()
            && self.stroke.is_none()
            && self.line_width.is_none()
            && self.dash.is_none()
            && self.round_caps.is_none()
    }

    /// Whether every number in the change is finite and every width and dash length isn't
    /// negative.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let colours_ok = [self.fill, self.stroke]
            .into_iter()
            .flatten()
            .flatten()
            .all(|colour| colour.components().iter().all(|c| c.is_finite()));
        let lengths = self.line_width.iter().chain(self.dash.iter().flatten());
        colours_ok && lengths.into_iter().all(|v| v.is_finite() && *v >= 0.0)
    }

    /// The change with `fill` set.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn with_fill(mut self, fill: Option<PaintColour>) -> Self {
        self.fill = Some(fill);
        self
    }

    /// The change with `stroke` set.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn with_stroke(mut self, stroke: Option<PaintColour>) -> Self {
        self.stroke = Some(stroke);
        self
    }

    /// The change with the line's `width` set.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn with_line_width(mut self, width: f64) -> Self {
        self.line_width = Some(width);
        self
    }

    /// The change with round or butt line caps set.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn with_round_caps(mut self, round: bool) -> Self {
        self.round_caps = Some(round);
        self
    }

    /// The change with the line's dash lengths set.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn with_dash(mut self, dash: Vec<f64>) -> Self {
        self.dash = Some(dash);
        self
    }
}

impl PaintColour {
    fn components(self) -> Vec<f64> {
        match self {
            Self::Gray(g) => vec![g],
            Self::Rgb(r, g, b) => vec![r, g, b],
            Self::Cmyk(c, m, y, k) => vec![c, m, y, k],
        }
    }
}

/// What a painting operator paints and how.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four independent facts a painting operator encodes"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Painting {
    fill: bool,
    stroke: bool,
    even_odd: bool,
    close: bool,
}

impl Painting {
    /// What the keyword paints; `n` and anything else paints nothing.
    fn of(keyword: &[u8]) -> Self {
        let (fill, stroke, even_odd, close) = match keyword {
            b"S" => (false, true, false, false),
            b"s" => (false, true, false, true),
            b"f" | b"F" => (true, false, false, false),
            b"f*" => (true, false, true, false),
            b"B" => (true, true, false, false),
            b"B*" => (true, true, true, false),
            b"b" => (true, true, false, true),
            b"b*" => (true, true, true, true),
            _ => (false, false, false, false),
        };
        Self {
            fill,
            stroke,
            even_odd,
            close,
        }
    }

    /// The operator that paints this way.
    fn keyword(self) -> &'static [u8] {
        match (self.fill, self.stroke, self.even_odd, self.close) {
            (false, false, ..) => b"n",
            (false, true, _, false) => b"S",
            (false, true, _, true) => b"s",
            (true, false, false, _) => b"f",
            (true, false, true, _) => b"f*",
            (true, true, false, false) => b"B",
            (true, true, true, false) => b"B*",
            (true, true, false, true) => b"b",
            (true, true, true, true) => b"b*",
        }
    }
}

impl ContentOps {
    /// The object's outline, in page space.
    ///
    /// # Errors
    /// [`NotEditable::ContentUnreadable`] when the object isn't a path, its graphics state
    /// wasn't recorded (see [`Recorder`](super::Recorder)) or an operand isn't a number.
    ///
    /// Added in 0.8.0.
    pub fn path(&self, id: ContentObjectId, frame: &PageFrame) -> Result<VectorPath, NotEditable> {
        let (ops, to_page) = self.vector_object(id, frame)?;
        let mut segments = Vec::new();
        let mut here = PointPt::default();
        let mut start = PointPt::default();
        for operation in ops.iter().filter(|o| is_construction(o)) {
            let values = numbers(&operation.operands)?;
            let at = |i: usize| -> Result<PointPt, NotEditable> {
                let (x, y) = to_page.apply(
                    *values.get(i).ok_or(NotEditable::ContentUnreadable)?,
                    *values.get(i + 1).ok_or(NotEditable::ContentUnreadable)?,
                );
                Ok(PointPt::from_points(x, y))
            };
            match &operation.keyword[..] {
                b"m" => {
                    here = at(0)?;
                    start = here;
                    segments.push(VectorSegment::MoveTo(here));
                }
                b"l" => {
                    here = at(0)?;
                    segments.push(VectorSegment::LineTo(here));
                }
                b"c" => {
                    let (c1, c2, to) = (at(0)?, at(2)?, at(4)?);
                    segments.push(VectorSegment::CurveTo { c1, c2, to });
                    here = to;
                }
                // `v` and `y` repeat the current point or the end point as a control point.
                b"v" => {
                    let (c2, to) = (at(0)?, at(2)?);
                    segments.push(VectorSegment::CurveTo { c1: here, c2, to });
                    here = to;
                }
                b"y" => {
                    let (c1, to) = (at(0)?, at(2)?);
                    segments.push(VectorSegment::CurveTo { c1, c2: to, to });
                    here = to;
                }
                b"h" => {
                    segments.push(VectorSegment::Close);
                    here = start;
                }
                b"re" => {
                    // `x y w h re`: the rectangle's four corners, closed.
                    let (x, y, w, h) = (values.first(), values.get(1), values.get(2), values.get(3));
                    let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) else {
                        return Err(NotEditable::ContentUnreadable);
                    };
                    let corner = |dx: f64, dy: f64| {
                        let (px, py) = to_page.apply(x + dx, y + dy);
                        PointPt::from_points(px, py)
                    };
                    start = corner(0.0, 0.0);
                    here = start;
                    segments.extend([
                        VectorSegment::MoveTo(start),
                        VectorSegment::LineTo(corner(*w, 0.0)),
                        VectorSegment::LineTo(corner(*w, *h)),
                        VectorSegment::LineTo(corner(0.0, *h)),
                        VectorSegment::Close,
                    ]);
                }
                // `ops` was filtered to the construction operators above, which the arms cover.
                _ => return Err(NotEditable::ContentUnreadable),
            }
        }
        VectorPath::new(segments).ok_or(NotEditable::ContentUnreadable)
    }

    /// Redraws the path through `path`'s points, in page space; its paint, and its clip when it
    /// has one, stay as they were.
    ///
    /// # Errors
    /// [`NotEditable::ContentUnreadable`] as [`ContentOps::path`], or when the object's
    /// transformation can't be inverted.
    ///
    /// Added in 0.8.0.
    pub fn edit_path(&mut self, id: ContentObjectId, path: &VectorPath, frame: &PageFrame) -> Result<(), NotEditable> {
        let (ops, to_page) = self.vector_object(id, frame)?;
        let to_object = to_page.invert().ok_or(NotEditable::ContentUnreadable)?;
        let first = ops
            .iter()
            .position(is_construction)
            .ok_or(NotEditable::ContentUnreadable)?;
        let drawn = construction_ops(path, &to_object);
        let mut new: Vec<ContentOp> = ops.iter().filter(|o| !is_construction(o)).cloned().collect();
        // Everything before the first construction operator is kept, so that operator's place
        // is `first` in the result: the new points go there, after an earlier edit's `q … cm`.
        new.splice(first..first, drawn);
        self.replace(id, new);
        Ok(())
    }

    /// How the object paints.
    ///
    /// # Errors
    /// [`NotEditable::ContentUnreadable`] when the object isn't a path or its graphics state
    /// wasn't recorded.
    ///
    /// Added in 0.8.0.
    pub fn paint(&self, id: ContentObjectId, frame: &PageFrame) -> Result<ObjectPaint, NotEditable> {
        let (ops, to_page) = self.vector_object(id, frame)?;
        let state = self.state_of(id)?;
        let scale = line_scale(&to_page)?;
        let painting = painting_of(&ops);
        let brush = |painted: bool, color: &CurrentColor| match (painted, PaintColour::of(color)) {
            (false, _) => Brush::Unpainted,
            (true, Some(colour)) => Brush::Colour(colour),
            (true, None) => Brush::Other,
        };
        Ok(ObjectPaint {
            fill: brush(painting.fill, &state.fill),
            stroke: brush(painting.stroke, &state.stroke),
            line_width: state.line_width * scale,
            dash: state.dash.array.iter().map(|d| d * scale).collect(),
        })
    }

    /// Changes how the object paints: written as `q`, the colour and line operators, the object
    /// and `Q`, so what follows draws as before. Taking a fill or stroke away, or giving one to
    /// an object that had none, changes the painting operator too.
    ///
    /// # Errors
    /// [`NotEditable::ClippingPath`] for an object that clips what follows;
    /// [`NotEditable::ContentUnreadable`] as [`ContentOps::path`].
    ///
    /// Added in 0.8.0.
    pub fn set_paint(
        &mut self,
        id: ContentObjectId,
        change: &PaintChange,
        frame: &PageFrame,
    ) -> Result<(), NotEditable> {
        let (ops, to_page) = self.vector_object(id, frame)?;
        self.own_ops(id)?;
        let scale = line_scale(&to_page)?;
        let current = painting_of(&ops);
        let wanted = Painting {
            fill: change.fill.as_ref().map_or(current.fill, Option::is_some),
            stroke: change.stroke.as_ref().map_or(current.stroke, Option::is_some),
            ..current
        };
        let mut state = Vec::new();
        state.extend(change.fill.flatten().map(|c| c.set(false)));
        state.extend(change.stroke.flatten().map(|c| c.set(true)));
        if let Some(width) = change.line_width {
            state.push(op(b"w", vec![Object::number(width / scale)]));
        }
        if let Some(round) = change.round_caps {
            state.push(op(b"J", vec![Object::Integer(i64::from(round))]));
        }
        if let Some(dash) = &change.dash {
            let lengths = dash.iter().map(|d| Object::number(d / scale)).collect();
            state.push(op(b"d", vec![Object::Array(lengths), Object::number(0.0)]));
        }
        let first = ops
            .iter()
            .position(is_construction)
            .ok_or(NotEditable::ContentUnreadable)?;
        // The new state goes after any wrapper an earlier edit put around the object, so it
        // wins over what that edit set.
        let mut new = vec![op(b"q", Vec::new())];
        new.extend(ops.iter().take(first).cloned());
        new.extend(state);
        for operation in ops.iter().skip(first) {
            if is_path_end(operation) && wanted != current {
                new.push(op(wanted.keyword(), Vec::new()));
            } else {
                new.push(operation.clone());
            }
        }
        new.push(op(b"Q", Vec::new()));
        self.replace(id, new);
        Ok(())
    }

    /// Clips the object to `clip`, a path in page space: written as `q`, the clip, the object
    /// and `Q`. A text object's state is written again after it, as it is after a move.
    ///
    /// # Errors
    /// [`NotEditable::ClippingPath`] for an object that clips what follows (its clip is edited
    /// with [`ContentOps::edit_path`]); [`NotEditable::ContentUnreadable`] when its graphics
    /// state wasn't recorded or its transformation can't be inverted.
    ///
    /// Added in 0.8.0.
    pub fn set_clip(&mut self, id: ContentObjectId, clip: &VectorPath, frame: &PageFrame) -> Result<(), NotEditable> {
        let (ops, ctm) = self.editable(id)?;
        let to_object = frame
            .to_user_space_matrix()
            .then(&ctm.invert().ok_or(NotEditable::ContentUnreadable)?);
        let leaked = leaked_state(&ops);
        let mut new = vec![op(b"q", Vec::new())];
        new.extend(construction_ops(clip, &to_object));
        new.extend([op(b"W", Vec::new()), op(b"n", Vec::new())]);
        new.extend(ops);
        new.push(op(b"Q", Vec::new()));
        new.extend(leaked);
        self.replace(id, new);
        Ok(())
    }

    /// The clipping paths that clip the object: its own `W` or `W*` when it is a clipping path,
    /// otherwise the ones its enclosing `q … Q` blocks set before it, innermost last.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn clipping_objects(&self, id: ContentObjectId) -> Vec<ContentObjectId> {
        let Some(object) = self.object(id) else {
            return Vec::new();
        };
        let range = object.operators();
        if self.ops.get(range.clone()).unwrap_or_default().iter().any(sets_clip) {
            return vec![id];
        }
        let mut found = Vec::new();
        // Walk back to the start of the content. A `Q` opens a block that is already closed, so
        // everything in it is skipped, down to its `q`; a `W` seen outside every such block
        // clips what is after it, in the object's own block or one around it.
        let mut closed = 0_usize;
        for index in (0..range.start).rev() {
            let Some(operation) = self.ops.get(index) else {
                continue;
            };
            match &operation.keyword[..] {
                b"Q" => closed += 1,
                b"q" => closed = closed.saturating_sub(1),
                _ if closed == 0 && sets_clip(operation) => {
                    if let Some(owner) = self.objects.iter().find(|o| o.operators().contains(&index)) {
                        found.push(owner.id());
                    }
                }
                _ => {}
            }
        }
        found.reverse();
        found
    }

    /// Takes `clips` off: the `W` or `W*` goes from each of those clipping paths, so the
    /// objects they clipped draw whole. The path stays and paints as before.
    ///
    /// # Errors
    /// [`NotEditable::ContentUnreadable`] when one of the objects doesn't exist.
    ///
    /// Added in 0.8.0.
    pub fn release_clips(&mut self, clips: &[ContentObjectId]) -> Result<(), NotEditable> {
        for &clip in clips {
            let range = self.object(clip).ok_or(NotEditable::ContentUnreadable)?.operators();
            let kept: Vec<ContentOp> = self
                .ops
                .get(range)
                .unwrap_or_default()
                .iter()
                .filter(|o| !sets_clip(o))
                .cloned()
                .collect();
            self.replace(clip, kept);
        }
        Ok(())
    }

    /// Draws the object with no soft mask: written as `q`, `/name gs`, the object and `Q`, where
    /// `name` is an `ExtGState` whose `/SMask` is `/None`. A text object's state is written again
    /// after it.
    ///
    /// # Errors
    /// [`NotEditable::ClippingPath`] for an object that clips what follows;
    /// [`NotEditable::ContentUnreadable`] when its graphics state wasn't recorded.
    ///
    /// Added in 0.8.0.
    pub fn set_no_soft_mask(&mut self, id: ContentObjectId, name: laminapdf_syntax::Name) -> Result<(), NotEditable> {
        let (ops, _) = self.editable(id)?;
        let leaked = leaked_state(&ops);
        let mut new = vec![op(b"q", Vec::new()), op(b"gs", vec![Object::Name(name)])];
        new.extend(ops);
        new.push(op(b"Q", Vec::new()));
        new.extend(leaked);
        self.replace(id, new);
        Ok(())
    }

    /// Whether the graphics state the object draws in has a soft mask.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn has_soft_mask(&self, id: ContentObjectId) -> bool {
        self.object(id)
            .and_then(super::ContentObject::state)
            .is_some_and(|state| state.soft_mask)
    }

    /// The object's operators and the matrix from the space the path's coordinates are in to
    /// page space: the object's transformation after any `cm` before the path, which an earlier
    /// edit wrapped around it.
    fn vector_object(&self, id: ContentObjectId, frame: &PageFrame) -> Result<(Vec<ContentOp>, Matrix), NotEditable> {
        let object = self.object(id).ok_or(NotEditable::ContentUnreadable)?;
        if object.kind() != ContentObjectKind::Path {
            return Err(NotEditable::ContentUnreadable);
        }
        let ops = self.ops.get(object.operators()).unwrap_or_default().to_vec();
        let mut ctm = self.state_of(id)?.ctm;
        for operation in ops.iter().take_while(|o| !is_construction(o)) {
            if operation.keyword[..] == *b"cm" {
                let m = Matrix::from_slice(&numbers(&operation.operands)?).ok_or(NotEditable::ContentUnreadable)?;
                ctm = m.then(&ctm);
            }
        }
        let to_page = frame
            .to_user_space_matrix()
            .invert()
            .ok_or(NotEditable::ContentUnreadable)?;
        Ok((ops, ctm.then(&to_page)))
    }
}

/// Whether the operator makes the path a clip (`W` or `W*`).
fn sets_clip(operation: &ContentOp) -> bool {
    matches!(&operation.keyword[..], b"W" | b"W*")
}

/// The operands as numbers.
fn numbers(operands: &[Object]) -> Result<Vec<f64>, NotEditable> {
    operands
        .iter()
        .map(|o| o.as_f64().ok_or(NotEditable::ContentUnreadable))
        .collect()
}

/// How much `to_page` scales a length, for turning a page-space line width into the object's.
fn line_scale(to_page: &Matrix) -> Result<f64, NotEditable> {
    let area = (to_page.a * to_page.d - to_page.b * to_page.c).abs();
    if area.is_finite() && area > f64::EPSILON {
        Ok(area.sqrt())
    } else {
        Err(NotEditable::ContentUnreadable)
    }
}

/// The operators that draw `path`, its page-space points taken into the object's space by
/// `to_object`.
fn construction_ops(path: &VectorPath, to_object: &Matrix) -> Vec<ContentOp> {
    let point = |p: PointPt| {
        let (x, y) = to_object.apply(p.x.get(), p.y.get());
        [Object::number(x), Object::number(y)]
    };
    path.segments()
        .iter()
        .map(|segment| match *segment {
            VectorSegment::MoveTo(p) => op(b"m", point(p).to_vec()),
            VectorSegment::LineTo(p) => op(b"l", point(p).to_vec()),
            VectorSegment::CurveTo { c1, c2, to } => {
                op(b"c", [point(c1), point(c2), point(to)].into_iter().flatten().collect())
            }
            VectorSegment::Close => op(b"h", Vec::new()),
        })
        .collect()
}

#[cfg(test)]
#[path = "vector_tests.rs"]
mod tests;
