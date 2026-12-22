//! The boxes the marks keep beside the gaps a page's plan writes.

use std::collections::BTreeSet;

use laminapdf_model::PointPt;

use super::super::Selector;
use super::super::geometry::{overlaps, subtract};
use super::super::relay::OverlayBox;
use super::MarkQuad;
use crate::annot::Redact;

/// How near, in points, a piece of an area mark may come to a band and still touch it.
const TOUCH: f64 = 0.5;

/// The boxes the marks keep on their own: the parts of area marks outside the bands of the
/// lines that lost text (a band reaches across the page, so a box edge never falls where the
/// removed text ended), and the quads of a text mark that took nothing (one that took only
/// invisible text draws none: its quads are as wide as what it took).
pub(super) fn area_boxes(
    selector: &Selector,
    quads: &[MarkQuad],
    bands: &[[f64; 4]],
    marks: &[Redact],
    text: &laminapdf_text::PageText,
    taken: &BTreeSet<usize>,
) -> Vec<OverlayBox> {
    let to_user = |(x, y): (f64, f64)| {
        let u = selector.frame.to_user_space(PointPt::from_points(x, y));
        [u.x, u.y]
    };
    let mut out = Vec::new();
    for MarkQuad { quad, area, mark } in quads {
        let Some(mark) = marks.get(*mark) else { continue };
        if *area {
            // A piece that touches a band shares an edge with the line it lost text on: the
            // mark's own edges along the line would show how wide the removed text was, so only
            // pieces apart from every band (over an image or a drawing) are filled.
            let apart = |p: &[f64; 4]| {
                bands
                    .iter()
                    .all(|b| p[0] > b[2] + TOUCH || p[2] < b[0] - TOUCH || p[1] > b[3] + TOUCH || p[3] < b[1] - TOUCH)
            };
            for [x0, y0, x1, y1] in subtract(super::super::select::box_of(quad), bands)
                .into_iter()
                .filter(apart)
            {
                out.push(OverlayBox {
                    corners: [
                        to_user((x0, y1)),
                        to_user((x1, y1)),
                        to_user((x1, y0)),
                        to_user((x0, y0)),
                    ],
                    look: mark.look.clone(),
                    colour: None,
                });
            }
        } else {
            let took = taken.iter().any(|&g| {
                text.glyphs
                    .get(g)
                    .is_some_and(|t| overlaps(&t.quad.map(|p| (p.x.get(), p.y.get())), quad))
            });
            if !took {
                out.push(OverlayBox {
                    corners: quad.map(to_user),
                    look: mark.look.clone(),
                    colour: None,
                });
            }
        }
    }
    out
}
