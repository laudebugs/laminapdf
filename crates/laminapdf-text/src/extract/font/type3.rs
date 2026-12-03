//! A Type 3 glyph's own box (ISO 32000-2 §9.6.4): where its procedure draws, which can lie
//! well outside the font's ascent and descent. Redaction joins it with the glyph's quad so a
//! mark that meets any of the glyph's ink takes the glyph (E12 plan §3.1).

use laminapdf_content::{ContentIter, Lexed, Operator};
use laminapdf_model::Matrix;
use laminapdf_syntax::Object;

/// How many operators of one glyph procedure are read for its drawn box; a longer one is
/// unbounded ([`GlyphBox::Unbounded`]).
const MAX_OPERATORS: usize = 10_000;

/// What a glyph procedure's `Do` draws, from the font's `/Resources`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum XObjectBox {
    /// An image: the unit square of its space.
    Image,
    /// A form: its `/BBox` through its `/Matrix`.
    Form([f64; 4], Matrix),
}

/// The box a glyph procedure draws within, in glyph space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum GlyphBox {
    /// Its `d1` box joined with the box around what it draws.
    Bounded([f64; 4]),
    /// It draws something that can't be bounded here: text, a shading, a form or image the
    /// font's resources don't name, or more operators than are read. Taken as wide as
    /// [`UNBOUNDED`], so a mark anywhere near the glyph takes it.
    Unbounded,
}

/// How far an unbounded glyph is taken to reach, in thousandths of text space on every side:
/// ten em.
pub(super) const UNBOUNDED: [f64; 4] = [-10_000.0, -10_000.0, 11_000.0, 11_000.0];

/// The box a glyph procedure gives in glyph space: its `d1` box joined with the box around what
/// it draws (path points, grown by half the line width; an image as the unit square and a form
/// as its `/BBox` through its `/Matrix`, both through `cm`), so ink outside a stated `d1` box
/// still counts. `xobject` names what a `Do` draws. `None` when it draws nothing and states no
/// box.
pub(super) fn glyph_box(procedure: &[u8], xobject: &dyn Fn(&[u8]) -> Option<XObjectBox>) -> Option<GlyphBox> {
    let mut drawn = Bounds::default();
    let mut ctm = Matrix::IDENTITY;
    let mut stack: Vec<(Matrix, f64)> = Vec::new();
    let mut width = 1.0_f64;
    let mut read = 0_usize;
    for item in ContentIter::new(procedure) {
        read += 1;
        if read > MAX_OPERATORS {
            return Some(GlyphBox::Unbounded);
        }
        let Ok(Lexed::Op(op)) = item else { continue };
        let numbers: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
        let pad = width.abs() / 2.0 * (ctm.a * ctm.d - ctm.b * ctm.c).abs().sqrt();
        let point = |drawn: &mut Bounds, x: f64, y: f64| {
            let (x, y) = ctm.apply(x, y);
            drawn.add(x - pad, y - pad);
            drawn.add(x + pad, y + pad);
        };
        let corners = |drawn: &mut Bounds, [x0, y0, x1, y1]: [f64; 4], m: &Matrix| {
            for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                let (x, y) = m.then(&ctm).apply(x, y);
                drawn.add(x, y);
            }
        };
        match (op.operator, &numbers[..]) {
            (Operator::GlyphWidthBBox, &[_, _, x0, y0, x1, y1]) => {
                if x1 > x0 && y1 > y0 {
                    drawn.add(x0, y0);
                    drawn.add(x1, y1);
                }
            }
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
            (Operator::MoveTo | Operator::LineTo, &[x, y]) => point(&mut drawn, x, y),
            (Operator::CurveTo, &[x1, y1, x2, y2, x3, y3]) => {
                point(&mut drawn, x1, y1);
                point(&mut drawn, x2, y2);
                point(&mut drawn, x3, y3);
            }
            (Operator::CurveToV | Operator::CurveToY, &[x1, y1, x2, y2]) => {
                point(&mut drawn, x1, y1);
                point(&mut drawn, x2, y2);
            }
            (Operator::Rectangle, &[x, y, w, h]) => {
                point(&mut drawn, x, y);
                point(&mut drawn, x + w, y + h);
            }
            (Operator::BeginInlineImage, _) => corners(&mut drawn, [0.0, 0.0, 1.0, 1.0], &Matrix::IDENTITY),
            (Operator::PaintXObject, _) => {
                let name = op.operands.first().and_then(|o| match o {
                    Object::Name(n) => Some(n.0.as_slice()),
                    _ => None,
                });
                match name.and_then(xobject) {
                    Some(XObjectBox::Image) => corners(&mut drawn, [0.0, 0.0, 1.0, 1.0], &Matrix::IDENTITY),
                    Some(XObjectBox::Form(bbox, m)) => corners(&mut drawn, bbox, &m),
                    None => return Some(GlyphBox::Unbounded),
                }
            }
            // What these draw can't be bounded from the procedure alone.
            (
                Operator::ShowText
                | Operator::ShowTextAdjusted
                | Operator::NextLineShowText
                | Operator::SpacingNextLineShowText
                | Operator::Shading,
                _,
            ) => return Some(GlyphBox::Unbounded),
            _ => {}
        }
    }
    drawn.get().map(GlyphBox::Bounded)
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
pub(super) fn in_text_space(glyph: GlyphBox, font_matrix: &Matrix) -> [f64; 4] {
    let [x0, y0, x1, y1] = match glyph {
        GlyphBox::Bounded(b) => b,
        GlyphBox::Unbounded => return UNBOUNDED,
    };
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

    fn none(_: &[u8]) -> Option<XObjectBox> {
        None
    }

    fn bounded(procedure: &[u8]) -> Option<GlyphBox> {
        glyph_box(procedure, &none)
    }

    #[test]
    fn a_d1_box_is_joined_with_what_the_procedure_draws() {
        assert_eq!(
            bounded(b"500 0 -10 -200 510 900 d1 0 w 0 3000 1000 1000 re f"),
            Some(GlyphBox::Bounded([-10.0, -200.0, 1000.0, 4000.0]))
        );
    }

    #[test]
    fn a_zero_d1_box_falls_back_to_what_the_procedure_draws() {
        assert_eq!(
            bounded(b"500 0 0 0 0 0 d1 0 w 100 -50 400 1200 re f"),
            Some(GlyphBox::Bounded([100.0, -50.0, 500.0, 1150.0]))
        );
    }

    #[test]
    fn the_drawn_box_follows_cm_and_restores_it() {
        assert_eq!(
            bounded(b"500 0 d0 q 2 0 0 2 10 0 cm 0 0 m 10 10 l Q 0 w 0 0 m 5 5 l S"),
            Some(GlyphBox::Bounded([0.0, -1.0, 31.0, 21.0]))
        );
    }

    #[test]
    fn a_procedure_that_draws_nothing_has_no_box() {
        assert_eq!(bounded(b"500 0 0 0 0 0 d1"), None);
    }

    #[test]
    fn a_form_is_bounded_by_its_box_through_its_matrix_and_cm() {
        let lookup = |name: &[u8]| {
            (name == b"Fm0").then_some(XObjectBox::Form(
                [0.0, 0.0, 10.0, 10.0],
                Matrix::new([1.0, 0.0, 0.0, 1.0, 100.0, 0.0]),
            ))
        };
        assert_eq!(
            glyph_box(b"500 0 d0 q 2 0 0 2 0 0 cm /Fm0 Do Q", &lookup),
            Some(GlyphBox::Bounded([200.0, 0.0, 220.0, 20.0]))
        );
    }

    #[test]
    fn text_a_shading_or_an_unknown_xobject_leaves_the_glyph_unbounded() {
        for procedure in [
            &b"500 0 d0 BT /F1 12 Tf (x) Tj ET"[..],
            b"500 0 d0 /Sh0 sh",
            b"500 0 d0 /Missing Do",
        ] {
            assert_eq!(bounded(procedure), Some(GlyphBox::Unbounded));
        }
    }

    #[test]
    fn the_font_matrix_takes_the_box_to_thousandths_of_text_space() {
        let m = Matrix::new([0.01, 0.0, 0.0, 0.01, 0.0, 0.0]);
        assert_eq!(
            in_text_space(GlyphBox::Bounded([0.0, -10.0, 50.0, 90.0]), &m),
            [0.0, -100.0, 500.0, 900.0]
        );
        assert_eq!(in_text_space(GlyphBox::Unbounded, &m), UNBOUNDED);
    }
}
