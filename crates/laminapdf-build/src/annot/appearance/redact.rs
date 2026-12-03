//! Redaction marks (ISO 32000-2 §12.5.6.23) before they are applied: an outline of each quad,
//! or of the area, and nothing inside it, so the text under the mark stays readable (E12 plan
//! §2). The outline sits inside the mark's box, so the appearance's `/Rect` is the box itself
//! and reading the mark back gives the same area.

use laminapdf_ops::{Redact, RedactArea};

use super::{DeviceColor, Drawn, Paint, bounds};
use crate::surface::n;

/// The outline's width, in points.
const WIDTH: f64 = 1.0;

/// The appearance of an unapplied mark: a red outline (or the mark's `/C`).
pub(crate) fn redact(mark: &Redact, paint: &Paint) -> Option<Drawn> {
    let quads = mark.area.quads();
    let bbox = match &mark.area {
        RedactArea::Area { rect } => *rect,
        _ => bounds(quads.iter().flatten().copied(), 0.0)?,
    };
    let mut drawn = Drawn::new(bbox, paint.opacity, false);
    let c = &mut drawn.content;
    paint.color_or(DeviceColor::Rgb(1.0, 0.0, 0.0)).stroke(c);
    c.set_line_width(n(WIDTH));
    for quad in &quads {
        let [ul, ur, ll, lr] = inset(*quad, WIDTH / 2.0);
        c.move_to(n(ll.x), n(ll.y));
        c.line_to(n(lr.x), n(lr.y));
        c.line_to(n(ur.x), n(ur.y));
        c.line_to(n(ul.x), n(ul.y));
        c.close_path();
    }
    c.stroke();
    Some(drawn)
}

/// The quad moved `by` towards its centre on each side, so a stroke of twice that width stays
/// inside it; a quad too small for that collapses onto its centre.
fn inset(quad: [laminapdf_model::UserSpacePoint; 4], by: f64) -> [laminapdf_model::UserSpacePoint; 4] {
    let cx = quad.iter().map(|p| p.x).sum::<f64>() / 4.0;
    let cy = quad.iter().map(|p| p.y).sum::<f64>() / 4.0;
    quad.map(|p| {
        let toward = |v: f64, c: f64| {
            if (v - c).abs() <= by {
                c
            } else if v > c {
                v - by
            } else {
                v + by
            }
        };
        laminapdf_model::UserSpacePoint::new(toward(p.x, cx), toward(p.y, cy))
    })
}

#[cfg(test)]
mod tests {
    use laminapdf_model::UserSpaceRect;
    use laminapdf_ops::RedactLook;

    use super::*;

    fn paint() -> Paint {
        Paint {
            color: None,
            opacity: 1.0,
            intent: None,
        }
    }

    #[test]
    fn an_area_mark_outlines_inside_its_box_and_fills_nothing() {
        let mark = Redact::new(
            RedactArea::area(UserSpaceRect::from_corners(10.0, 20.0, 110.0, 40.0)),
            RedactLook::default(),
        );
        let drawn = redact(&mark, &paint()).unwrap();
        assert_eq!(drawn.bbox, UserSpaceRect::from_corners(10.0, 20.0, 110.0, 40.0));
        let content = String::from_utf8(drawn.content()).unwrap();
        assert_eq!(
            content,
            "1 0 0 RG\n1 w\n10.5 20.5 m\n109.5 20.5 l\n109.5 39.5 l\n10.5 39.5 l\nh\nS"
        );
    }
}
