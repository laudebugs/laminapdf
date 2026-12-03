//! A Type 3 glyph's own box (ISO 32000-2 §9.6.4): where its procedure draws, which can lie
//! well outside the font's ascent and descent. Redaction joins it with the glyph's quad so a
//! mark that meets any of the glyph's ink takes the glyph (E12 plan §3.1).

use laminapdf_content::{ContentIter, Lexed, Operator};
use laminapdf_model::Matrix;
use laminapdf_syntax::Object;

/// How many operators of one glyph procedure are read for its drawn box; a longer one keeps the
/// box read so far, joined with the font's.
const MAX_OPERATORS: usize = 10_000;

/// The box a glyph procedure gives in glyph space: its `d1` box when that has area, else the
/// box around what it draws (path points, grown by half the line width, and images as the unit
/// square, through `cm`); `None` when it draws nothing it can bound.
pub(super) fn glyph_box(procedure: &[u8]) -> Option<[f64; 4]> {
    let mut drawn = Bounds::default();
    let mut ctm = Matrix::IDENTITY;
    let mut stack: Vec<(Matrix, f64)> = Vec::new();
    let mut width = 1.0_f64;
    let mut first = true;
    for item in ContentIter::new(procedure).take(MAX_OPERATORS) {
        let Ok(Lexed::Op(op)) = item else { continue };
        let numbers: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
        if std::mem::take(&mut first)
            && op.operator == Operator::GlyphWidthBBox
            && let [_, _, x0, y0, x1, y1] = numbers[..]
            && x1 > x0
            && y1 > y0
            && [x0, y0, x1, y1].iter().all(|v| v.is_finite())
        {
            return Some([x0, y0, x1, y1]);
        }
        let pad = width.abs() / 2.0 * (ctm.a * ctm.d - ctm.b * ctm.c).abs().sqrt();
        let mut point = |x: f64, y: f64| {
            let (x, y) = ctm.apply(x, y);
            drawn.add(x - pad, y - pad);
            drawn.add(x + pad, y + pad);
        };
        match (op.operator, &numbers[..]) {
            (Operator::Save, _) => stack.push((ctm, width)),
            (Operator::Restore, _) => {
                if let Some((m, w)) = stack.pop() {
                    (ctm, width) = (m, w);
                }
            }
            (Operator::Transform, &[_, _, _, _, _, _]) => {
                if let Some(m) = Matrix::from_slice(&numbers) {
                    ctm = m.then(&ctm);
                }
            }
            (Operator::LineWidth, &[w]) => width = w,
            (Operator::MoveTo | Operator::LineTo, &[x, y]) => point(x, y),
            (Operator::CurveTo, &[x1, y1, x2, y2, x3, y3]) => {
                point(x1, y1);
                point(x2, y2);
                point(x3, y3);
            }
            (Operator::CurveToV | Operator::CurveToY, &[x1, y1, x2, y2]) => {
                point(x1, y1);
                point(x2, y2);
            }
            (Operator::Rectangle, &[x, y, w, h]) => {
                point(x, y);
                point(x + w, y + h);
            }
            // An image fills the unit square of its space; so may a form.
            (Operator::BeginInlineImage | Operator::PaintXObject, _) => {
                for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let (x, y) = ctm.apply(x, y);
                    drawn.add(x, y);
                }
            }
            _ => {}
        }
    }
    drawn.get()
}

/// A running bounding box.
#[derive(Default)]
struct Bounds(Option<[f64; 4]>);

impl Bounds {
    fn add(&mut self, x: f64, y: f64) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        self.0 = Some(match self.0 {
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        });
    }

    fn get(&self) -> Option<[f64; 4]> {
        self.0.filter(|[x0, y0, x1, y1]| x1 > x0 && y1 > y0)
    }
}

/// `glyph_box` mapped to thousandths of text space by `/FontMatrix` (the box around its four
/// corners).
pub(super) fn in_text_space(glyph: [f64; 4], font_matrix: &Matrix) -> [f64; 4] {
    let [x0, y0, x1, y1] = glyph;
    let mut out = Bounds::default();
    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let (x, y) = font_matrix.apply(x, y);
        out.add(x * 1000.0, y * 1000.0);
    }
    out.0.unwrap_or([0.0; 4])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_d1_box_with_area_is_the_glyphs_box() {
        assert_eq!(
            glyph_box(b"500 0 -10 -200 510 900 d1 0 0 m 1000 1000 l S"),
            Some([-10.0, -200.0, 510.0, 900.0])
        );
    }

    #[test]
    fn a_zero_d1_box_falls_back_to_what_the_procedure_draws() {
        assert_eq!(
            glyph_box(b"500 0 0 0 0 0 d1 0 w 100 -50 400 1200 re f"),
            Some([100.0, -50.0, 500.0, 1150.0])
        );
    }

    #[test]
    fn the_drawn_box_follows_cm_and_restores_it() {
        assert_eq!(
            glyph_box(b"500 0 d0 q 2 0 0 2 10 0 cm 0 0 m 10 10 l Q 0 w 0 0 m 5 5 l S"),
            Some([0.0, -1.0, 31.0, 21.0])
        );
    }

    #[test]
    fn a_procedure_that_draws_nothing_has_no_box() {
        assert_eq!(glyph_box(b"500 0 0 0 0 0 d1"), None);
    }

    #[test]
    fn the_font_matrix_takes_the_box_to_thousandths_of_text_space() {
        let m = Matrix::new([0.01, 0.0, 0.0, 0.01, 0.0, 0.0]);
        assert_eq!(in_text_space([0.0, -10.0, 50.0, 90.0], &m), [0.0, -100.0, 500.0, 900.0]);
    }
}
