//! Laying a page's lines out again after their glyphs went (E12 plan §3.2): each visual line
//! that lost glyphs is split into segments, each segment that lost glyphs is laid out from the
//! edge its paragraph shares, and its gaps are boxed. What can't move with a segment refuses
//! the apply: it was placed where the removed text ended.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::ContentOps;
use laminapdf_model::PointPt;
use laminapdf_text::is_right_to_left;

use super::super::Selector;
use super::super::geometry::{bounds, overlaps, span};
use super::layout::{self, Axes, Fate, LineGlyph, Segment, V, anchor, lay_out, segments};
use super::overlay::OverlayBox;
use super::written::shown;
use super::{MarkQuad, Places, Split, Work, lines};
use crate::annot::Redact;
use crate::error::{Error, Result};

/// A segment of a line as its neighbours see it: the line's direction, and the segment's start
/// and end on its baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SegmentSpan {
    along: V,
    start: V,
    end: V,
}

/// How parallel two lines must be (the cosine between them) to judge each other's alignment.
const PARALLEL: f64 = 0.99;

/// How far from a line, in ems, another must be to be a neighbour (not the line itself), and
/// how far it may be.
const NEIGHBOUR_NEAREST: f64 = 0.3;
const NEIGHBOUR_FARTHEST: f64 = 3.0;

/// How far beyond a segment's glyphs, in ems, a drawing still counts as on its line: an
/// underline sits under the descenders, a strike through the middle.
const BAND_PAD: f64 = 0.5;

/// How far beyond a segment's glyphs, in ems, the middle of a glyph off its baseline (a
/// superscript, a subscript) still counts as on its line.
const GLYPH_PAD: f64 = 0.25;

/// How much two glyphs of a line may overlap along it, as a share of the narrower one's natural
/// advance, before the line counts as drawn twice.
const OVERLAP: f64 = 0.5;

/// What laying out a page's lines again found.
pub(super) struct Relayout<'a> {
    ir: &'a ContentOps,
    text: &'a laminapdf_text::PageText,
    selector: &'a Selector,
    places: &'a Places,
    taken: &'a BTreeSet<usize>,
    work: &'a Work,
    index: usize,
    /// The text objects of lines that lost glyphs, each split glyph by glyph.
    pub(super) splits: BTreeMap<usize, Split>,
    /// The new origin of each glyph that moves.
    pub(super) moved: BTreeMap<usize, V>,
    /// The overlay's boxes over the gaps.
    pub(super) boxes: Vec<OverlayBox>,
    /// The bands across the page of the lines that lost glyphs, in page space, which area marks
    /// don't fill on their own.
    pub(super) bands: Vec<[f64; 4]>,
    /// White space that goes with the removed stretches round it ([`layout::Laid::spaces`]).
    pub(super) spaces: BTreeSet<usize>,
    /// Invisible text over a scan on a line that lost glyphs, which keeps its place (§3.2).
    pub(super) under_scan: BTreeSet<usize>,
    /// Every line's segments, for judging each other's alignment.
    neighbours: Vec<SegmentSpan>,
    /// The page's images, in page space.
    images: Vec<[f64; 4]>,
    /// The page's visual lines ([`lines::visual_lines`]).
    lines: Vec<Vec<usize>>,
    /// The visual line each glyph is on, by position in `lines`.
    line_of: BTreeMap<usize, usize>,
    /// What the page draws besides its own text (paths, images, shadings, forms) and the
    /// rectangles of its annotations, each as four corners in the page's default user space.
    drawings: Vec<[V; 4]>,
}

/// The page-space box of an IR object's bounds.
pub(super) fn rect(b: &laminapdf_model::RectPt) -> [f64; 4] {
    [b.x0.get(), b.y0.get(), b.x1.get(), b.y1.get()]
}

/// What a page's layout reads: its IR, its text and selection, where each glyph is, and what
/// the marks take.
#[derive(Clone, Copy)]
pub(super) struct PageRead<'a> {
    pub(super) ir: &'a ContentOps,
    pub(super) text: &'a laminapdf_text::PageText,
    pub(super) selector: &'a Selector,
    pub(super) places: &'a Places,
    pub(super) taken: &'a BTreeSet<usize>,
}

impl<'a> Relayout<'a> {
    /// The layout of page `index` as `read`; `annotations` are the rectangles of the page's
    /// annotations other than marks, in user space.
    pub(super) fn new(read: PageRead<'a>, annotations: Vec<[V; 4]>, work: &'a Work, index: usize) -> Result<Self> {
        let PageRead {
            ir,
            text,
            selector,
            places,
            taken,
        } = read;
        let objects = ir.objects().iter().filter_map(|o| Some((o.kind(), rect(&o.bounds()?))));
        let images = objects
            .clone()
            .filter(|(kind, _)| *kind == laminapdf_content::ContentObjectKind::Image)
            .map(|(_, r)| r)
            .collect();
        let to_user = |x: f64, y: f64| {
            let u = selector.frame.to_user_space(PointPt::from_points(x, y));
            [u.x, u.y]
        };
        let mut drawings: Vec<[V; 4]> = objects
            .filter(|(kind, _)| *kind != laminapdf_content::ContentObjectKind::Text)
            .map(|(_, [x0, y0, x1, y1])| [to_user(x0, y0), to_user(x1, y0), to_user(x1, y1), to_user(x0, y1)])
            .collect();
        drawings.extend(annotations);
        let baselines: Vec<lines::Placed> = text
            .glyphs
            .iter()
            .map(|g| lines::Placed {
                origin: [g.origin.x, g.origin.y],
                advance: [g.advance.0, g.advance.1],
                size: g.size,
            })
            .collect();
        work.spend(baselines.len())?;
        let mut relayout = Self {
            ir,
            text,
            selector,
            places,
            taken,
            work,
            index,
            splits: BTreeMap::new(),
            moved: BTreeMap::new(),
            boxes: Vec::new(),
            bands: Vec::new(),
            spaces: BTreeSet::new(),
            under_scan: BTreeSet::new(),
            neighbours: Vec::new(),
            images,
            lines: lines::visual_lines(&baselines),
            line_of: BTreeMap::new(),
            drawings,
        };
        relayout.line_of = relayout
            .lines
            .iter()
            .enumerate()
            .flat_map(|(k, line)| line.iter().map(move |&g| (g, k)))
            .collect();
        relayout.neighbours = relayout.every_segment()?;
        Ok(relayout)
    }

    fn incomplete(&self, reason: &'static str) -> Error {
        Error::RedactionIncomplete {
            page: self.index,
            reason,
        }
    }

    /// A page-space point in the page's default user space.
    fn user(&self, p: &PointPt) -> V {
        let u = self.selector.frame.to_user_space(PointPt::new(p.x, p.y));
        [u.x, u.y]
    }

    /// How far up from `axes` the quads of `glyphs` reach, lowest and highest.
    fn up_span(&self, axes: &Axes, glyphs: impl IntoIterator<Item = usize>) -> Option<(f64, f64)> {
        span(
            glyphs
                .into_iter()
                .filter_map(|g| self.text.glyphs.get(g))
                .flat_map(|t| t.quad.iter())
                .map(|p| axes.up_of(self.user(p))),
        )
    }

    /// Every line's segments as they stand, for judging each other's alignment.
    fn every_segment(&self) -> Result<Vec<SegmentSpan>> {
        let mut out = Vec::new();
        for line in &self.lines {
            self.work.spend(line.len())?;
            let glyphs: Vec<LineGlyph> = line.iter().filter_map(|&g| self.glyph(g, Fate::Kept, 0.0)).collect();
            let Some(axes) = Axes::of(&glyphs) else { continue };
            for segment in segments(&axes, glyphs) {
                out.push(SegmentSpan {
                    along: axes.along,
                    start: axes.at(segment.start, 0.0),
                    end: axes.at(segment.end, 0.0),
                });
            }
        }
        Ok(out)
    }

    /// The page's glyph `g` as the layout reads it.
    fn glyph(&self, g: usize, fate: Fate, natural: f64) -> Option<LineGlyph> {
        let glyph = self.text.glyphs.get(g)?;
        Some(LineGlyph {
            index: g,
            origin: [glyph.origin.x, glyph.origin.y],
            advance: [glyph.advance.0, glyph.advance.1],
            natural,
            size: glyph.size,
            space: !glyph.text.is_empty() && glyph.text.chars().all(char::is_whitespace),
            fate,
            visible: !glyph.invisible,
        })
    }

    /// The text object `object` split glyph by glyph, read once.
    fn split(&mut self, object: usize) -> Result<&Split> {
        if !self.splits.contains_key(&object) {
            let id = self
                .ir
                .objects()
                .get(object)
                .map(laminapdf_content::ContentObject::id)
                .ok_or_else(|| self.incomplete("its content changed while it was read"))?;
            if self.ir.removal_refusal(id).is_some() {
                return Err(self.incomplete("a mark takes text that clips what follows it"));
            }
            let members = self.places.members(object);
            self.work.spend(members.len())?;
            let split = shown(&self.text.glyphs, members)
                .and_then(|shown| self.ir.natural_advances(id, &shown).ok().map(|n| (shown, n)));
            self.splits.insert(object, split);
        }
        self.splits
            .get(&object)
            .ok_or_else(|| self.incomplete("its content changed while it was read"))
    }

    /// Lays out again every line that lost glyphs.
    pub(super) fn run(&mut self, marks: &[Redact], quads: &[MarkQuad]) -> Result<()> {
        let lines: Vec<Vec<usize>> = self
            .lines
            .iter()
            .filter(|l| l.iter().any(|g| self.taken.contains(g)))
            .cloned()
            .collect();
        for line in lines {
            self.work.spend(line.len())?;
            let mut glyphs = Vec::with_capacity(line.len());
            for &g in &line {
                glyphs.extend(self.line_glyph(g)?);
            }
            let axes = Axes::of(&glyphs).ok_or_else(|| self.incomplete("a line under a mark can't be measured"))?;
            for segment in segments(&axes, glyphs) {
                if segment.lost() {
                    self.segment(&axes, &segment, marks, quads)?;
                }
            }
        }
        Ok(())
    }

    /// Glyph `g` of a line that lost glyphs, with what happens to it.
    fn line_glyph(&mut self, g: usize) -> Result<Option<LineGlyph>> {
        let Some(glyph) = self.text.glyphs.get(g) else {
            return Ok(None);
        };
        let place = self.places.of(g);
        let (fate, natural) = match place.object {
            Some(object) => {
                let fate = if self.taken.contains(&g) {
                    Fate::Removed
                } else if glyph.invisible && self.over_image(g) {
                    self.under_scan.insert(g);
                    Fate::Fixed
                } else {
                    Fate::Kept
                };
                match self.split(object)? {
                    Some((_, natural)) => (fate, natural.get(place.position).copied().unwrap_or([0.0, 0.0])),
                    // A text object that can't be split goes whole.
                    None => (Fate::Removed, [0.0, 0.0]),
                }
            }
            None if place.in_form => (Fate::Fixed, [0.0, 0.0]),
            None => return Err(self.incomplete("a line under a mark shows text outside a text object")),
        };
        // The natural advance along the glyph's own advance.
        let natural = match layout::unit([glyph.advance.0, glyph.advance.1]) {
            Some([dx, dy]) => natural[0] * dx + natural[1] * dy,
            None => natural[0].hypot(natural[1]),
        };
        Ok(self.glyph(g, fate, natural))
    }

    /// Whether glyph `g`'s middle lies on an image the page draws: invisible text over a scan.
    fn over_image(&self, g: usize) -> bool {
        let Some(glyph) = self.text.glyphs.get(g) else {
            return false;
        };
        let (sx, sy) = glyph
            .quad
            .iter()
            .fold((0.0, 0.0), |(x, y), p| (x + p.x.get() / 4.0, y + p.y.get() / 4.0));
        self.images
            .iter()
            .any(|[x0, y0, x1, y1]| (*x0..=*x1).contains(&sx) && (*y0..=*y1).contains(&sy))
    }

    /// Lays out one segment that lost glyphs, and boxes its gaps.
    fn segment(&mut self, axes: &Axes, segment: &Segment, marks: &[Redact], quads: &[MarkQuad]) -> Result<()> {
        // Invisible text over a scan keeps its place: its gap is under the image (§3.1).
        if segment
            .glyphs
            .iter()
            .all(|g| g.fate == Fate::Fixed || (g.fate == Fate::Removed && !g.visible))
        {
            return Ok(());
        }
        self.nothing_fixed_after_the_gap(axes, segment)?;
        self.nothing_drawn_twice(axes, segment)?;
        let right_to_left = segment.glyphs.iter().any(|g| {
            self.text
                .glyphs
                .get(g.index)
                .is_some_and(|t| t.text.chars().any(is_right_to_left))
        });
        let edge = anchor(
            segment.start,
            segment.end,
            right_to_left,
            &self.neighbours_of(axes, segment)?,
        );
        let laid = lay_out(axes, segment, edge);
        let from_start = edge
            == if right_to_left {
                layout::Anchor::End
            } else {
                layout::Anchor::Start
            };
        self.one_transformation(segment, &laid.targets, from_start)?;
        self.moved.extend(laid.targets);
        self.spaces.extend(laid.spaces);
        // Every glyph that stays on the segment has a new place or goes: one left where it was
        // would keep the removed width.
        if segment
            .glyphs
            .iter()
            .any(|g| g.fate == Fate::Kept && !self.moved.contains_key(&g.index) && !self.spaces.contains(&g.index))
        {
            return Err(self.incomplete("a glyph on a line under a mark has no new place"));
        }
        self.push_band(axes, segment);
        for gap in laid.gaps.iter().filter(|g| g.visible) {
            let Some((lo, hi)) = self.up_span(axes, [gap.first]) else {
                continue;
            };
            let look = self.look_of(gap.first, marks, quads);
            self.boxes.push(OverlayBox {
                corners: [
                    axes.at(gap.from, lo),
                    axes.at(gap.to, lo),
                    axes.at(gap.to, hi),
                    axes.at(gap.from, hi),
                ],
                look,
            });
        }
        Ok(())
    }

    /// The look of the mark that took glyph `g`: the first whose quads meet it, else the page's
    /// first mark's.
    fn look_of(&self, g: usize, marks: &[Redact], quads: &[MarkQuad]) -> crate::annot::RedactLook {
        let page_quad = self.text.glyphs.get(g).map(|t| t.quad.map(|p| (p.x.get(), p.y.get())));
        let mark = page_quad
            .and_then(|q| quads.iter().find(|m| overlaps(&m.quad, &q)))
            .map_or(0, |m| m.mark);
        marks
            .get(mark)
            .or_else(|| marks.first())
            .map(|m| m.look.clone())
            .unwrap_or_default()
    }

    /// The segments of the lines just above and below `segment` that overlap it along its line,
    /// as their starts and ends along it.
    fn neighbours_of(&self, axes: &Axes, segment: &Segment) -> Result<Vec<(f64, f64)>> {
        let em = segment.glyphs.iter().map(|g| g.size).fold(0.0_f64, f64::max);
        self.work.spend(self.neighbours.len())?;
        Ok(self
            .neighbours
            .iter()
            .filter(|n| {
                let across = axes.up_of(n.start).abs();
                n.along[0] * axes.along[0] + n.along[1] * axes.along[1] > PARALLEL
                    && across > NEIGHBOUR_NEAREST * em
                    && across <= NEIGHBOUR_FARTHEST * em
            })
            .map(|n| (axes.along_of(n.start), axes.along_of(n.end)))
            .filter(|(s, e)| s.min(*e) < segment.end && s.max(*e) > segment.start)
            .collect())
    }

    /// Notes the band of `segment`'s line across the whole page, in page space: what the area
    /// marks over it leave to the gap boxes. It is as tall as the removed glyphs and as long as
    /// the page is wide, so no edge of what is left of an area falls where the removed text
    /// ended.
    fn push_band(&mut self, axes: &Axes, segment: &Segment) {
        let removed = segment
            .glyphs
            .iter()
            .filter(|g| g.fate == Fate::Removed)
            .map(|g| g.index);
        let Some((low, high)) = self.up_span(axes, removed) else {
            return;
        };
        let far = super::super::MARK_REACH;
        let corners = [
            axes.at(-far, low),
            axes.at(far, low),
            axes.at(far, high),
            axes.at(-far, high),
        ];
        let page = corners.map(|[x, y]| {
            let p = self.selector.frame.to_page(laminapdf_model::UserSpacePoint::new(x, y));
            (p.x.get(), p.y.get())
        });
        if let Some(band) = bounds(page.iter().copied()) {
            self.bands.push(band);
        }
    }

    /// Refuses a segment that holds, after its first removed glyph and within 2 em of its end,
    /// something that can't move with it: text a form draws, a glyph off the line's baseline (a
    /// superscript, a subscript in a text object of its own) whose middle is within a quarter em
    /// of the line's band, or
    /// a drawing or an annotation within half an em of the band. Its place was set by where the
    /// removed text ended.
    fn nothing_fixed_after_the_gap(&self, axes: &Axes, segment: &Segment) -> Result<()> {
        let removed = segment.glyphs.iter().filter(|g| g.fate == Fate::Removed);
        let Some((gap, _)) = span(removed.map(|g| axes.along_of(g.origin))) else {
            return Ok(());
        };
        let form_text = segment
            .glyphs
            .iter()
            .any(|g| g.fate == Fate::Fixed && self.places.of(g.index).in_form && axes.along_of(g.origin) > gap);
        if form_text {
            return Err(self.incomplete("text a form draws follows a removed stretch on its line"));
        }
        let Some((low, high)) = self.up_span(axes, segment.glyphs.iter().map(|g| g.index)) else {
            return Ok(());
        };
        let em = segment.glyphs.iter().map(|g| g.size).fold(0.0_f64, f64::max);
        let after = After {
            gap,
            reach: segment.end + layout::COLUMN_GAP * em,
            low,
            high,
        };
        // Glyphs the layout doesn't move: on another visual line, or of no line at all.
        let in_segment: BTreeSet<usize> = segment.glyphs.iter().map(|g| g.index).collect();
        self.work.spend(self.text.glyphs.len())?;
        let stays = self.text.glyphs.iter().enumerate().any(|(g, t)| {
            !in_segment.contains(&g) && after.holds_middle(axes, &t.quad.map(|p| self.user(&p)), GLYPH_PAD * em)
        });
        if stays {
            return Err(self.incomplete("a glyph off the line follows a removed stretch on its line"));
        }
        self.work.spend(self.drawings.len())?;
        if self
            .drawings
            .iter()
            .any(|corners| after.holds(axes, corners, BAND_PAD * em))
        {
            return Err(self.incomplete("a drawing follows a removed stretch on its line"));
        }
        Ok(())
    }

    /// The transformation glyph `g` is drawn through; `None` when the content wasn't recorded.
    fn ctm_of(&self, g: usize) -> Option<laminapdf_model::Matrix> {
        self.places
            .of(g)
            .object
            .and_then(|o| self.ir.objects().get(o))
            .and_then(laminapdf_content::ContentObject::state)
            .map(|s| s.ctm)
    }

    /// Refuses a segment whose removed glyphs and the glyphs it moves aren't all drawn through
    /// one transformation; and one laid out from its far edge or its middle (`from_start` false)
    /// through a transformation other than the page's own that nothing off its line shares (no
    /// text of another line, no drawing). A text object placed by a `cm` (or a form's matrix) of
    /// its own, where the removed text ended or where its own width puts its end at a margin,
    /// keeps that place in the operator however its text is laid out inside it, so the
    /// transformation would hold the width; one the paragraph's other lines or its drawings
    /// share was set for more than the line.
    fn one_transformation(&self, segment: &Segment, moved: &[(usize, V)], from_start: bool) -> Result<()> {
        let moved: BTreeSet<usize> = moved.iter().map(|(g, _)| *g).collect();
        let mut first: Option<laminapdf_model::Matrix> = None;
        for glyph in segment
            .glyphs
            .iter()
            .filter(|g| g.fate == Fate::Removed || moved.contains(&g.index))
        {
            let ctm = self.ctm_of(glyph.index);
            match (first, ctm) {
                (_, None) => return Err(self.incomplete("a line under a mark can't be measured")),
                (None, Some(ctm)) => first = Some(ctm),
                (Some(seen), Some(ctm)) if seen == ctm => {}
                _ => {
                    return Err(self.incomplete("text on a line under a mark is placed by a transformation of its own"));
                }
            }
        }
        let Some(ctm) = first else { return Ok(()) };
        if from_start || ctm == laminapdf_model::Matrix::IDENTITY {
            // Laid out from where its writing starts, which the line's width didn't set (a lone
            // line misjudged as such is the plan's residual), or in the page's own space.
            return Ok(());
        }
        // Glyphs on the segment's own line don't count: their transformation may be its own.
        let line = segment.glyphs.first().and_then(|g| self.line_of.get(&g.index));
        self.work.spend(self.text.glyphs.len() + self.ir.objects().len())?;
        let shared = (0..self.text.glyphs.len()).any(|g| self.line_of.get(&g) != line && self.ctm_of(g) == Some(ctm))
            || self.ir.objects().iter().any(|o| {
                o.kind() != laminapdf_content::ContentObjectKind::Text && o.state().is_some_and(|s| s.ctm == ctm)
            });
        if shared {
            Ok(())
        } else {
            Err(self.incomplete("text on a line under a mark is placed by a transformation of its own"))
        }
    }

    /// Refuses a segment holding two glyphs that overlap along the line by more than half the
    /// narrower one's natural advance, whatever their baselines: text drawn twice (a fake bold, an
    /// invisible copy over the text) or stacked, which laid out end to end would be garbled, and
    /// whose order on the line would follow content order, which can tell lengths. Marks with no
    /// advance (accents) are left out.
    fn nothing_drawn_twice(&self, axes: &Axes, segment: &Segment) -> Result<()> {
        let twice = segment.glyphs.windows(2).any(|pair| {
            let [a, b] = pair else { return false };
            let narrower = a.natural.min(b.natural);
            let overlap = axes.along_of(a.origin) + a.natural - axes.along_of(b.origin);
            narrower > 1e-9 && overlap > OVERLAP * narrower
        });
        if twice {
            return Err(self.incomplete("a line under a mark holds text drawn twice or stacked"));
        }
        Ok(())
    }
}

/// The part of a line after a removed stretch: from the stretch's start (`gap`) to 2 em past
/// the segment's end (`reach`) along it, across its glyphs' band (`low` to `high`).
struct After {
    gap: f64,
    reach: f64,
    low: f64,
    high: f64,
}

impl After {
    /// Whether the box with `corners` starts in it, its band grown by `pad` across.
    fn holds(&self, axes: &Axes, corners: &[V], pad: f64) -> bool {
        let along = span(corners.iter().map(|c| axes.along_of(*c)));
        let across = span(corners.iter().map(|c| axes.up_of(*c)));
        along.is_some_and(|(start, _)| start > self.gap && start < self.reach)
            && across.is_some_and(|(lo, hi)| lo < self.high + pad && hi > self.low - pad)
    }

    /// Whether the glyph box with `corners` starts in it with its middle across the band grown
    /// by `pad`: a superscript or a subscript, not the line above or below.
    fn holds_middle(&self, axes: &Axes, corners: &[V], pad: f64) -> bool {
        let along = span(corners.iter().map(|c| axes.along_of(*c)));
        let across = span(corners.iter().map(|c| axes.up_of(*c)));
        along.is_some_and(|(start, _)| start > self.gap && start < self.reach)
            && across.is_some_and(|(lo, hi)| {
                let middle = f64::midpoint(lo, hi);
                middle < self.high + pad && middle > self.low - pad
            })
    }
}
