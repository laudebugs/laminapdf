//! Plane geometry for glyph selection, in page space (ADR 0027: points, y down): convex
//! quadrilaterals that overlap with positive area, and rectangles cut around text.

/// A point.
pub(crate) type P = (f64, f64);

/// A convex quadrilateral, corners in order around it.
pub(crate) type Quad = [P; 4];

/// The signed doubled area of `q`; zero for a quad that is a line or a point.
fn area(q: &Quad) -> f64 {
    edges(q).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum()
}

/// The quad's edges, each from a corner to the next, the last back to the first.
fn edges(q: &Quad) -> impl Iterator<Item = (P, P)> + '_ {
    q.iter().copied().zip(q.iter().copied().cycle().skip(1))
}

/// Whether `q` has area worth comparing.
pub(crate) fn has_area(q: &Quad) -> bool {
    area(q).abs() > 1e-9
}

/// The projections of `q` onto `axis`: the least and greatest.
fn project(q: &Quad, axis: P) -> (f64, f64) {
    q.iter()
        .map(|p| p.0 * axis.0 + p.1 * axis.1)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

/// Whether two convex quadrilaterals overlap in an area greater than zero: no edge normal of
/// either separates them, and a shared edge or corner doesn't count (E12 plan §3.1). A quad
/// with no area (a glyph with no width) overlaps when any of its points is strictly inside the
/// other.
pub(crate) fn overlaps(a: &Quad, b: &Quad) -> bool {
    const EPS: f64 = 1e-9;
    match (has_area(a), has_area(b)) {
        (true, true) => {}
        (false, true) => return touches_inside(a, b),
        (true, false) => return touches_inside(b, a),
        (false, false) => return false,
    }
    for q in [a, b] {
        for (p0, p1) in edges(q) {
            let axis = (p0.1 - p1.1, p1.0 - p0.0);
            if axis.0 == 0.0 && axis.1 == 0.0 {
                continue;
            }
            let (alo, ahi) = project(a, axis);
            let (blo, bhi) = project(b, axis);
            if ahi <= blo + EPS || bhi <= alo + EPS {
                return false;
            }
        }
    }
    true
}

/// Whether the quad with no area `flat` (a segment or a point) has its centre or a corner
/// strictly inside `q`.
fn touches_inside(flat: &Quad, q: &Quad) -> bool {
    let centre = (
        flat.iter().map(|p| p.0).sum::<f64>() / 4.0,
        flat.iter().map(|p| p.1).sum::<f64>() / 4.0,
    );
    std::iter::once(centre)
        .chain(flat.iter().copied())
        .any(|p| strictly_inside(q, p))
}

/// Whether `p` is strictly inside the convex quad `q`.
pub(crate) fn strictly_inside(q: &Quad, p: P) -> bool {
    let sign = area(q).signum();
    edges(q).all(|(a, b)| {
        let cross = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
        cross * sign > 1e-9
    })
}

/// Whether the segment from `a` to `b` runs through the inside of the convex quad `q` for a
/// length greater than zero (Cyrus–Beck clipping); a segment that only touches an edge or a
/// corner doesn't. A segment of no length crosses when its point is strictly inside.
pub(crate) fn segment_crosses(a: P, b: P, q: &Quad) -> bool {
    let along = (b.0 - a.0, b.1 - a.1);
    let length = along.0.hypot(along.1);
    if length <= 1e-9 {
        return strictly_inside(q, a);
    }
    if !has_area(q) {
        return false;
    }
    let sign = area(q).signum();
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (p0, p1) in edges(q) {
        // The edge's inward normal, for a quad wound either way.
        let normal = (-(p1.1 - p0.1) * sign, (p1.0 - p0.0) * sign);
        let denominator = normal.0 * along.0 + normal.1 * along.1;
        let distance = normal.0 * (a.0 - p0.0) + normal.1 * (a.1 - p0.1);
        if denominator.abs() < 1e-12 {
            if distance <= 1e-9 {
                return false;
            }
            continue;
        }
        let at = -distance / denominator;
        if denominator > 0.0 {
            lo = lo.max(at);
        } else {
            hi = hi.min(at);
        }
        if lo >= hi {
            return false;
        }
    }
    (hi - lo) * length > 1e-9
}

/// Whether the quad's corners, in order, go round a convex shape with area: every turn the same
/// way. A quad whose corners cross (a bow tie) isn't.
#[cfg(laminapdf_unstable_redaction)]
pub(crate) fn convex(q: &Quad) -> bool {
    let turn = |from: P, at: P, to: P| (at.0 - from.0) * (to.1 - at.1) - (at.1 - from.1) * (to.0 - at.0);
    let turns = [0, 1, 2, 3].map(|k| {
        let corner = |i: usize| q.get((k + i) % 4).copied().unwrap_or_default();
        turn(corner(0), corner(1), corner(2))
    });
    turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0)
}

/// Whether the quad's corners all lie on one line (or one point): a quad with no area that
/// isn't a crossed one, whose two lobes' areas cancel.
#[cfg(laminapdf_unstable_redaction)]
pub(crate) fn flat(q: &Quad) -> bool {
    let twice_area = |p: P, r: P, t: P| ((r.0 - p.0) * (t.1 - p.1) - (r.1 - p.1) * (t.0 - p.0)).abs();
    let corner = |i: usize| q.get(i).copied().unwrap_or_default();
    [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]
        .iter()
        .all(|[i, j, k]| twice_area(corner(*i), corner(*j), corner(*k)) <= 1e-9)
}

/// The least and the greatest of `values`, `None` when there are none or one isn't finite.
#[cfg(laminapdf_unstable_redaction)]
pub(crate) fn span(values: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    let (lo, hi) = values
        .into_iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

/// The axis-aligned box around `points`.
pub(crate) fn bounds(points: impl IntoIterator<Item = P>) -> Option<[f64; 4]> {
    points.into_iter().fold(None, |acc, (x, y)| {
        if !(x.is_finite() && y.is_finite()) {
            return acc;
        }
        Some(match acc {
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        })
    })
}

/// The quad of the axis-aligned box `[x0, y0, x1, y1]`.
pub(crate) const fn rect_quad([x0, y0, x1, y1]: [f64; 4]) -> Quad {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// `q` grown by `by` on every side: the box around it, larger. For the 1-point tolerance of
/// invisible text; a box errs wider than the quad itself, which removes more, never less.
pub(crate) fn grown(q: &Quad, by: f64) -> Quad {
    let [x0, y0, x1, y1] = bounds(q.iter().copied()).unwrap_or([0.0; 4]);
    rect_quad([x0 - by, y0 - by, x1 + by, y1 + by])
}

/// What is left of the box `r` after cutting out each of `holes`: up to four boxes per hole,
/// none of zero area.
pub(crate) fn subtract(r: [f64; 4], holes: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut pieces = vec![r];
    for h in holes {
        let mut next = Vec::with_capacity(pieces.len() * 4);
        for p in pieces {
            let [x0, y0, x1, y1] = p;
            let (hx0, hy0, hx1, hy1) = (h[0].max(x0), h[1].max(y0), h[2].min(x1), h[3].min(y1));
            if hx0 >= hx1 || hy0 >= hy1 {
                next.push(p);
                continue;
            }
            let candidates = [
                [x0, y0, x1, hy0],
                [x0, hy1, x1, y1],
                [x0, hy0, hx0, hy1],
                [hx1, hy0, x1, hy1],
            ];
            next.extend(candidates.into_iter().filter(|[a, b, c, d]| c > a && d > b));
        }
        pieces = next;
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Quad {
        rect_quad([x0, y0, x1, y1])
    }

    #[test]
    fn boxes_that_share_only_an_edge_or_a_corner_do_not_overlap() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert!(!overlaps(&a, &rect(10.0, 0.0, 20.0, 10.0)));
        assert!(!overlaps(&a, &rect(10.0, 10.0, 20.0, 20.0)));
        assert!(overlaps(&a, &rect(9.99, 9.99, 20.0, 20.0)));
    }

    #[test]
    fn a_thin_sliver_of_overlap_counts() {
        assert!(overlaps(&rect(0.0, 0.0, 10.0, 10.0), &rect(9.9, -5.0, 30.0, 15.0)));
    }

    #[test]
    fn rotated_quads_are_separated_by_their_own_edges() {
        // A diamond beside a box: the boxes around them overlap, the shapes don't.
        let diamond = [(15.0, 0.0), (20.0, 5.0), (15.0, 10.0), (10.0, 5.0)];
        assert!(!overlaps(&rect(0.0, 0.0, 12.0, 2.0), &diamond));
        assert!(overlaps(&rect(0.0, 0.0, 12.0, 6.0), &diamond));
    }

    #[test]
    fn a_glyph_with_no_width_overlaps_when_it_lies_inside() {
        let line = [(5.0, 0.0), (5.0, 0.0), (5.0, 10.0), (5.0, 10.0)];
        assert!(overlaps(&line, &rect(0.0, 0.0, 10.0, 10.0)));
        assert!(!overlaps(&line, &rect(5.0, 0.0, 10.0, 10.0)));
    }

    #[test]
    fn a_segment_crosses_a_box_only_through_its_inside() {
        let q = rect(0.0, 0.0, 10.0, 10.0);
        assert!(segment_crosses((-5.0, 5.0), (5.0, 5.0), &q));
        // Along an edge, or touching a corner, isn't through.
        assert!(!segment_crosses((-5.0, 0.0), (20.0, 0.0), &q));
        assert!(!segment_crosses((10.0, 0.0), (20.0, -10.0), &q));
        assert!(!segment_crosses((-5.0, 12.0), (20.0, 12.0), &q));
        // Wound the other way.
        let reversed = [(0.0, 0.0), (0.0, 10.0), (10.0, 10.0), (10.0, 0.0)];
        assert!(segment_crosses((5.0, -5.0), (5.0, 5.0), &reversed));
    }

    #[test]
    fn subtracting_a_band_leaves_what_is_above_below_and_beside_it() {
        let pieces = subtract([0.0, 0.0, 100.0, 100.0], &[[10.0, 40.0, 60.0, 50.0]]);
        assert_eq!(
            pieces,
            vec![
                [0.0, 0.0, 100.0, 40.0],
                [0.0, 50.0, 100.0, 100.0],
                [0.0, 40.0, 10.0, 50.0],
                [60.0, 40.0, 100.0, 50.0]
            ]
        );
    }

    #[test]
    fn a_hole_covering_the_box_leaves_nothing() {
        assert_eq!(subtract([0.0, 0.0, 10.0, 10.0], &[[-1.0, -1.0, 11.0, 11.0]]).len(), 0);
    }
}
