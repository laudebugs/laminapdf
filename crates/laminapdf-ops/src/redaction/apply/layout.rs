//! Where the glyphs of a line that lost some go (E12 plan §3.2): each removed stretch becomes a
//! gap of 2 em, and the line is laid out again from an edge its paragraph sets, with nothing
//! taken from the removed text. Pure geometry in the page's default user space, so it is tested
//! on its own.
//!
//! The kept glyphs of a segment (a line between column gaps) are set one after another at their
//! natural advance (no `Tc`, `Tw` or `TJ` number); between two of them, a jump wider than a
//! tenth of an em that doesn't follow a space becomes a fixed quarter em (a word space written
//! as a `TJ` number), and any other jump goes. The segment then keeps the edge its paragraph
//! shares: the start in writing order when a neighbouring line starts there too, else the far
//! edge when a neighbour ends there, else its middle (centred, or not known).

/// A point or a vector.
pub(super) type V = [f64; 2];

/// What happens to a glyph of a line that lost some.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// It stays and moves with the line.
    Kept,
    /// It goes.
    Removed,
    /// It stays where it is: drawn by a form, or invisible text over a scan.
    Fixed,
}

/// A glyph of a line, as the layout reads it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LineGlyph {
    /// Its position among the page's glyphs.
    pub(super) index: usize,
    /// Its origin.
    pub(super) origin: V,
    /// How far it moved the pen, with the spacing it was drawn with.
    pub(super) advance: V,
    /// How far it moves the pen with no spacing: its width at its size.
    pub(super) natural: f64,
    /// Its size.
    pub(super) size: f64,
    /// It stands for white space only.
    pub(super) space: bool,
    /// What happens to it.
    pub(super) fate: Fate,
    /// It is drawn visibly: a gap that takes it gets a box.
    pub(super) visible: bool,
}

/// A line's axes: an origin, the direction along it and the direction up from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Axes {
    pub(super) origin: V,
    pub(super) along: V,
    pub(super) up: V,
}

impl Axes {
    /// The axes of a line whose glyphs are `glyphs`: along the first advance that moves the
    /// pen, from the first glyph's origin. `None` when no glyph moves the pen.
    pub(super) fn of(glyphs: &[LineGlyph]) -> Option<Self> {
        let origin = glyphs.first()?.origin;
        let along = glyphs.iter().find_map(|g| unit(g.advance))?;
        Some(Self {
            origin,
            along,
            up: [-along[1], along[0]],
        })
    }

    /// How far along the line `p` is.
    pub(super) fn along_of(&self, p: V) -> f64 {
        (p[0] - self.origin[0]) * self.along[0] + (p[1] - self.origin[1]) * self.along[1]
    }

    /// How far up from the line `p` is.
    pub(super) fn up_of(&self, p: V) -> f64 {
        (p[0] - self.origin[0]) * self.up[0] + (p[1] - self.origin[1]) * self.up[1]
    }

    /// The point `a` along and `u` up.
    pub(super) fn at(&self, a: f64, u: f64) -> V {
        [
            self.origin[0] + self.along[0] * a + self.up[0] * u,
            self.origin[1] + self.along[1] * a + self.up[1] * u,
        ]
    }

    /// How far along the line the vector `v` reaches.
    pub(super) fn length_of(&self, v: V) -> f64 {
        v[0] * self.along[0] + v[1] * self.along[1]
    }
}

/// `v` scaled to length 1, or `None` for a vector too short to give a direction.
pub(super) fn unit(v: V) -> Option<V> {
    let len = v[0].hypot(v[1]);
    (len > 1e-9 && len.is_finite()).then(|| [v[0] / len, v[1] / len])
}

/// Glyphs of a line between column or tab gaps, in the order they sit along it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Segment {
    pub(super) glyphs: Vec<LineGlyph>,
    /// Where it starts and ends along the line.
    pub(super) start: f64,
    pub(super) end: f64,
}

impl Segment {
    /// Whether it lost a glyph.
    pub(super) fn lost(&self) -> bool {
        self.glyphs.iter().any(|g| g.fate == Fate::Removed)
    }
}

/// How wide a gap between two glyphs starts another column or table cell (E12 plan §3.2), in
/// ems of the larger glyph.
pub(super) const COLUMN_GAP: f64 = 2.0;

/// The width of the gap a removed stretch leaves, in ems of its first glyph (E12 plan §3.2).
pub(super) const PLACEHOLDER: f64 = 2.0;

/// A jump between two kept glyphs wider than this, in ems, is a word space.
const WORD_JUMP: f64 = 0.1;

/// The width a word space written as a jump is set at, in ems.
const WORD_SPACE: f64 = 0.25;

/// The line's glyphs in order along it, split where a gap wider than [`COLUMN_GAP`] ems lies
/// between two of them.
pub(super) fn segments(axes: &Axes, mut glyphs: Vec<LineGlyph>) -> Vec<Segment> {
    glyphs.sort_by(|a, b| {
        axes.along_of(a.origin)
            .total_cmp(&axes.along_of(b.origin))
            .then(a.index.cmp(&b.index))
    });
    let mut out: Vec<Segment> = Vec::new();
    for glyph in glyphs {
        let start = axes.along_of(glyph.origin);
        let end = start + axes.length_of(glyph.advance).max(0.0);
        match out.last_mut() {
            Some(open)
                if start - open.end <= COLUMN_GAP * open.glyphs.last().map_or(0.0, |g| g.size).max(glyph.size) =>
            {
                open.end = open.end.max(end);
                open.glyphs.push(glyph);
            }
            _ => out.push(Segment {
                glyphs: vec![glyph],
                start,
                end,
            }),
        }
    }
    out
}

/// Which edge of a segment its paragraph sets, so the line keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Anchor {
    /// The start along the line (the left of left-to-right text).
    Start,
    /// The end along the line.
    End,
    /// The middle: centred.
    Middle,
}

/// How close two edges must be to be the same, in user-space units.
const EDGE_SLACK: f64 = 0.5;

/// The edge a segment from `start` to `end` keeps, from the segments `neighbours` (start and end
/// along the same line) of the lines around it: its start in writing order (the right of
/// right-to-left text) when a neighbour shares it, else its far edge when a neighbour shares
/// that, else its middle when a neighbour shares its middle but not its start (centred text),
/// else its start in writing order. Keeping the writing start is the default: a lone line, a
/// heading or an indented first line starts where the margin or the indent puts it, which the
/// removed text didn't set; only a line misjudged this way (a lone right-aligned or centred one)
/// keeps an edge the width set.
pub(super) fn anchor(start: f64, end: f64, right_to_left: bool, neighbours: &[(f64, f64)]) -> Anchor {
    let near = |a: f64, b: f64| (a - b).abs() <= EDGE_SLACK;
    let starts = neighbours.iter().any(|(s, _)| near(*s, start));
    let ends = neighbours.iter().any(|(_, e)| near(*e, end));
    let middle = f64::midpoint(start, end);
    let centred = neighbours
        .iter()
        .any(|(s, e)| near(f64::midpoint(*s, *e), middle) && !near(*s, start));
    let (writing, far, keep_writing, keep_far) = if right_to_left {
        (ends, starts, Anchor::End, Anchor::Start)
    } else {
        (starts, ends, Anchor::Start, Anchor::End)
    };
    if writing {
        keep_writing
    } else if far {
        keep_far
    } else if centred {
        Anchor::Middle
    } else {
        keep_writing
    }
}

/// A gap a removed stretch leaves: from `from` to `to` along the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Gap {
    pub(super) from: f64,
    pub(super) to: f64,
    /// The stretch's first glyph in content order, whose size set the gap.
    pub(super) first: usize,
    /// Whether any of its glyphs was drawn visibly.
    pub(super) visible: bool,
}

/// A segment laid out again: each kept glyph's new origin, and the gaps.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Laid {
    pub(super) targets: Vec<(usize, V)>,
    pub(super) gaps: Vec<Gap>,
    /// Kept white space that goes with the removed stretches on both sides of it.
    pub(super) spaces: Vec<usize>,
}

/// `v` to a thousandth: an edge measured as a sum of advances keeps none of the sum's noise.
fn thousandth(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Lays `segment` out again (see the module's notes), keeping `anchor`'s edge.
pub(super) fn lay_out(axes: &Axes, segment: &Segment, anchor: Anchor) -> Laid {
    let glyphs: Vec<&LineGlyph> = segment.glyphs.iter().filter(|g| g.fate != Fate::Fixed).collect();
    let removed = removed_with_spaces(&glyphs);
    let mut laid = Laid::default();
    let mut at = 0.0_f64;
    let mut previous: Option<&LineGlyph> = None;
    let mut run: Option<usize> = None;
    let mut placed: Vec<(usize, f64, f64)> = Vec::new();
    for (k, glyph) in glyphs.iter().enumerate() {
        if removed.get(k).copied().unwrap_or(false) {
            if glyph.fate == Fate::Kept {
                laid.spaces.push(glyph.index);
            }
            if let Some(gap) = run.and_then(|open| laid.gaps.get_mut(open)) {
                if glyph.index < gap.first {
                    gap.first = glyph.index;
                }
                gap.visible |= glyph.visible && !glyph.space;
            } else {
                run = Some(laid.gaps.len());
                laid.gaps.push(Gap {
                    from: at,
                    to: at,
                    first: glyph.index,
                    visible: glyph.visible && !glyph.space,
                });
            }
            previous = None;
            continue;
        }
        if let Some(open) = run.take() {
            at = close_gap(segment, &mut laid.gaps, open, at);
        }
        if let Some(prev) = previous {
            let jump = axes.along_of(glyph.origin) - axes.along_of(prev.origin) - prev.natural;
            if !prev.space && jump > WORD_JUMP * prev.size {
                at += WORD_SPACE * prev.size;
            }
        }
        placed.push((glyph.index, at, axes.up_of(glyph.origin)));
        at += glyph.natural;
        previous = Some(glyph);
    }
    if let Some(open) = run {
        at = close_gap(segment, &mut laid.gaps, open, at);
    }
    let width = at;
    let left = match anchor {
        Anchor::Start => thousandth(segment.start),
        Anchor::End => thousandth(segment.end) - width,
        Anchor::Middle => thousandth(f64::midpoint(segment.start, segment.end)) - width / 2.0,
    };
    laid.targets = placed
        .into_iter()
        .map(|(index, along, up)| (index, axes.at(left + along, up)))
        .collect();
    for gap in &mut laid.gaps {
        gap.from += left;
        gap.to += left;
    }
    laid
}

/// Ends the open gap `open` [`PLACEHOLDER`] ems of its first glyph after it starts, and returns
/// where the line goes on from (`at` when the gap is gone).
fn close_gap(segment: &Segment, gaps: &mut [Gap], open: usize, at: f64) -> f64 {
    let Some(gap) = gaps.get_mut(open) else { return at };
    let em = segment
        .glyphs
        .iter()
        .find(|g| g.index == gap.first)
        .map_or(0.0, |g| g.size);
    gap.to = gap.from + PLACEHOLDER * em;
    gap.to
}

/// Which of `glyphs` go: the removed ones, and white space that only stands between two removed
/// stretches, so two removed words make one gap and their count isn't told by two.
fn removed_with_spaces(glyphs: &[&LineGlyph]) -> Vec<bool> {
    let mut out: Vec<bool> = glyphs.iter().map(|g| g.fate == Fate::Removed).collect();
    let mut k = 0;
    while k < glyphs.len() {
        let is_space = |i: usize| glyphs.get(i).is_some_and(|g| g.space && g.fate == Fate::Kept);
        if is_space(k) {
            let run_start = k;
            while is_space(k) {
                k += 1;
            }
            let before = run_start
                .checked_sub(1)
                .and_then(|i| out.get(i))
                .copied()
                .unwrap_or(false);
            let after = out.get(k).copied().unwrap_or(false);
            if before && after {
                for slot in out.get_mut(run_start..k).unwrap_or_default() {
                    *slot = true;
                }
            }
        } else {
            k += 1;
        }
    }
    out
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
