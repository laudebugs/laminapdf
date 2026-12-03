//! The page's visual lines (E12 plan §3.2): glyphs on one baseline, whatever order the content
//! draws them in. A line drawn in two passes (the words round a name first, the name later) is
//! one line here, so the text after the name moves with the rest of it.

use super::layout::V;

/// How far apart two baselines may be, in ems of the larger glyph, and still be one line.
const BASELINE_SLACK: f64 = 0.4;

/// A glyph as the grouping reads it: its origin, the direction it writes in and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placed {
    pub(super) origin: V,
    /// How far it moved the pen (a vector); zero for a glyph with no advance.
    pub(super) advance: V,
    pub(super) size: f64,
}

/// `v` scaled to length 1, or `None` for a vector too short to give a direction.
fn unit(v: V) -> Option<V> {
    let len = v[0].hypot(v[1]);
    (len > 1e-9 && len.is_finite()).then(|| [v[0] / len, v[1] / len])
}

/// The glyphs grouped into visual lines: by writing direction (to a thousandth), then by
/// baseline, a glyph joining the line before it when their baselines are within
/// [`BASELINE_SLACK`] ems. A glyph with no advance takes the direction of the glyph before it in
/// content order. Each line lists its glyphs in content order; the lines come in the order of
/// their first glyph. Sorting makes the work `n log n` in the number of glyphs.
pub(super) fn visual_lines(glyphs: &[Placed]) -> Vec<Vec<usize>> {
    let mut direction = [1.0, 0.0];
    let mut keyed: Vec<((i64, i64), f64, usize)> = Vec::with_capacity(glyphs.len());
    for (index, glyph) in glyphs.iter().enumerate() {
        if let Some(d) = unit(glyph.advance) {
            direction = d;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a unit vector's components times 1,000 fit an i64"
        )]
        let key = (
            (direction[0] * 1000.0).round() as i64,
            (direction[1] * 1000.0).round() as i64,
        );
        // How far up from the origin's line through (0, 0) the glyph sits.
        let baseline = -direction[1] * glyph.origin[0] + direction[0] * glyph.origin[1];
        if baseline.is_finite() {
            keyed.push((key, baseline, index));
        }
    }
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut previous: Option<((i64, i64), f64, f64)> = None;
    for (key, baseline, index) in keyed {
        let size = glyphs.get(index).map_or(0.0, |g| g.size.abs());
        let joins = previous.is_some_and(|(k, b, s)| k == key && baseline - b <= BASELINE_SLACK * s.max(size));
        match lines.last_mut() {
            Some(line) if joins => line.push(index),
            _ => lines.push(vec![index]),
        }
        previous = Some((key, baseline, size));
    }
    for line in &mut lines {
        line.sort_unstable();
    }
    lines.sort_by_key(|l| l.first().copied().unwrap_or(usize::MAX));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Placed {
        Placed {
            origin: [x, y],
            advance: [5.0, 0.0],
            size: 10.0,
        }
    }

    #[test]
    fn glyphs_on_one_baseline_make_one_line_whatever_order_they_come_in() {
        // "ab" on 700, then a line on 686, then "c" back on 700.
        let glyphs = [at(0.0, 700.0), at(5.0, 700.0), at(0.0, 686.0), at(10.0, 700.0)];
        assert_eq!(visual_lines(&glyphs), vec![vec![0, 1, 3], vec![2]]);
    }

    #[test]
    fn a_raised_glyph_stays_on_its_line_and_the_next_line_does_not_join() {
        let glyphs = [at(0.0, 700.0), at(5.0, 703.0), at(0.0, 694.0)];
        assert_eq!(visual_lines(&glyphs), vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn a_glyph_with_no_advance_writes_in_the_direction_before_it() {
        let mut mark = at(5.0, 700.0);
        mark.advance = [0.0, 0.0];
        let mut turned = at(300.0, 0.0);
        turned.advance = [0.0, 5.0];
        let glyphs = [at(0.0, 700.0), mark, turned];
        assert_eq!(visual_lines(&glyphs), vec![vec![0, 1], vec![2]]);
    }
}
