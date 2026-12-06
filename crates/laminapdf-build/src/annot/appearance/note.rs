//! Sticky-note icons (ISO 32000-2 §12.5.6.4, Table 183's seven names) and the caret
//! (§12.5.6.11). An icon is drawn in a 20-point square: the note's colour fills its shape and a
//! black outline draws it, so it reads on any page.

use laminapdf_model::UserSpaceRect;
use laminapdf_ops::{AttachmentIcon, CaretSymbol, NoteIcon};
use pdf_writer::Content;

use super::{DeviceColor, Drawn, Paint};
use crate::surface::n;

/// The side of an icon's square, in points: the note's, which places its Popup beside it.
const ICON: f64 = laminapdf_ops::Note::ICON;

use super::KAPPA;

/// The appearance of a note icon whose square has its lower-left corner at `(x, y)`.
pub(crate) fn note_icon(icon: NoteIcon, x: f64, y: f64, paint: &Paint) -> Drawn {
    let bbox = UserSpaceRect::from_corners(x, y, x + ICON, y + ICON);
    let mut drawn = Drawn::new(bbox, paint.opacity, false);
    let mut pen = Pen {
        c: &mut drawn.content,
        x,
        y,
    };
    paint.color_or(DeviceColor::Rgb(1.0, 0.82, 0.0)).fill(pen.c);
    paint.black().stroke(pen.c);
    pen.c.set_line_width(0.6);
    match icon {
        NoteIcon::Note => {
            pen.rect(3.0, 1.0, 14.0, 18.0);
            pen.c.fill_nonzero_and_stroke();
            for line in [14.0, 11.0, 8.0, 5.0] {
                pen.move_to(6.0, line);
                pen.line_to(14.0, line);
            }
            pen.c.stroke();
        }
        NoteIcon::Comment => {
            pen.move_to(2.0, 7.0);
            pen.line_to(18.0, 7.0);
            pen.line_to(18.0, 19.0);
            pen.line_to(2.0, 19.0);
            pen.c.close_path();
            pen.move_to(5.0, 7.0);
            pen.line_to(4.0, 1.5);
            pen.line_to(10.0, 7.0);
            pen.c.fill_nonzero_and_stroke();
        }
        NoteIcon::Key => {
            pen.circle(6.5, 13.5, 4.5);
            pen.c.fill_nonzero_and_stroke();
            pen.c.set_line_width(1.5);
            pen.move_to(9.5, 10.5);
            pen.line_to(17.5, 2.5);
            pen.move_to(14.5, 5.5);
            pen.line_to(16.5, 7.5);
            pen.move_to(12.0, 8.0);
            pen.line_to(14.0, 10.0);
            pen.c.stroke();
        }
        NoteIcon::Help => {
            pen.circle(10.0, 10.0, 9.0);
            pen.c.fill_nonzero_and_stroke();
            pen.c.set_line_width(1.6);
            pen.move_to(7.0, 12.5);
            pen.curve_to(7.0, 16.5, 13.0, 16.5, 13.0, 12.5);
            pen.curve_to(13.0, 10.0, 10.0, 10.0, 10.0, 7.5);
            pen.c.stroke();
            paint.black().fill(pen.c);
            pen.circle(10.0, 4.5, 1.0);
            pen.c.fill_nonzero();
        }
        NoteIcon::Paragraph => {
            pen.rect(1.0, 1.0, 18.0, 18.0);
            pen.c.fill_nonzero_and_stroke();
            paint.black().fill(pen.c);
            pen.c.set_line_width(1.2);
            pilcrow(&mut pen, 4.0, 3.0, 14.0);
        }
        NoteIcon::NewParagraph => {
            pen.move_to(10.0, 19.0);
            pen.line_to(2.0, 8.0);
            pen.line_to(18.0, 8.0);
            pen.c.close_path();
            pen.c.fill_nonzero_and_stroke();
            pen.c.set_line_width(1.2);
            for line in [5.0, 2.0] {
                pen.move_to(3.0, line);
                pen.line_to(17.0, line);
            }
            pen.c.stroke();
        }
        NoteIcon::Insert => {
            pen.move_to(10.0, 18.0);
            pen.line_to(2.0, 2.0);
            pen.line_to(18.0, 2.0);
            pen.c.close_path();
            pen.c.fill_nonzero_and_stroke();
        }
    }
    drawn
}

/// The appearance of a file attachment's icon whose square has its lower-left corner at
/// `(x, y)` (ISO 32000-2 Table 188's four names), drawn as a note's is: the attachment's colour
/// fills the shape and a black outline draws it.
pub(crate) fn attachment_icon(icon: AttachmentIcon, x: f64, y: f64, paint: &Paint) -> Drawn {
    let side = laminapdf_ops::FileAttachment::ICON;
    let bbox = UserSpaceRect::from_corners(x, y, x + side, y + side);
    let mut drawn = Drawn::new(bbox, paint.opacity, false);
    let mut pen = Pen {
        c: &mut drawn.content,
        x,
        y,
    };
    let color = paint.color_or(DeviceColor::Rgb(0.18, 0.42, 0.85));
    color.fill(pen.c);
    paint.black().stroke(pen.c);
    pen.c.set_line_width(0.6);
    match icon {
        AttachmentIcon::PushPin => {
            // An upright pin: its cap, its waist, the plate it presses down, then the needle.
            pen.rect(7.0, 15.0, 10.0, 3.5);
            pen.move_to(9.5, 15.0);
            pen.line_to(14.5, 15.0);
            pen.line_to(15.5, 10.0);
            pen.line_to(8.5, 10.0);
            pen.c.close_path();
            pen.rect(5.0, 8.0, 14.0, 2.0);
            pen.c.fill_nonzero_and_stroke();
            pen.c.set_line_width(1.2);
            pen.move_to(12.0, 8.0);
            pen.line_to(12.0, 1.0);
            pen.c.stroke();
        }
        AttachmentIcon::Graph => {
            for (bar_x, bar_h) in [(4.0, 7.0), (8.5, 12.0), (13.0, 9.0)] {
                pen.rect(bar_x, 3.0, 3.5, bar_h);
            }
            pen.c.fill_nonzero_and_stroke();
            pen.move_to(2.0, 18.0);
            pen.line_to(2.0, 2.0);
            pen.line_to(18.0, 2.0);
            pen.c.stroke();
        }
        AttachmentIcon::Tag => {
            pen.move_to(2.0, 11.0);
            pen.line_to(10.0, 19.0);
            pen.line_to(18.0, 19.0);
            pen.line_to(18.0, 11.0);
            pen.line_to(10.0, 3.0);
            pen.c.close_path();
            pen.c.fill_nonzero_and_stroke();
            pen.circle(14.5, 15.5, 1.4);
            pen.c.stroke();
        }
        AttachmentIcon::Paperclip => {
            color.stroke(pen.c);
            pen.c.set_line_width(1.8);
            // The outer loop up the right, round the top, down the left, round the bottom, and
            // the inner loop back up.
            pen.move_to(13.0, 6.0);
            pen.line_to(13.0, 15.0);
            pen.curve_to(13.0, 19.5, 6.0, 19.5, 6.0, 15.0);
            pen.line_to(6.0, 5.0);
            pen.curve_to(6.0, 1.0, 11.0, 1.0, 11.0, 5.0);
            pen.line_to(11.0, 14.0);
            pen.curve_to(11.0, 16.0, 8.0, 16.0, 8.0, 14.0);
            pen.line_to(8.0, 7.0);
            pen.c.stroke();
        }
    }
    drawn
}

/// The appearance of a caret filling `rect`: two sides bowed in a little, meeting at the top.
/// With a paragraph sign, the caret takes the lower half and the sign the upper.
///
/// On a page shown turned by `rotation` the caret is drawn in the turned frame, so it still
/// points up as the page is shown.
pub(crate) fn caret(symbol: CaretSymbol, rect: UserSpaceRect, rotation: u16, paint: &Paint) -> Drawn {
    let paragraph = match symbol {
        CaretSymbol::None => false,
        CaretSymbol::Paragraph => true,
    };
    let mut drawn = Drawn::new(rect, paint.opacity, false);
    let frame = super::upright(rect, rotation);
    let (w, h) = (frame.width, frame.height);
    let caret_h = if paragraph { h / 2.0 } else { h };
    // Upright, the drawing stays where it always was; turned, it is drawn in the turned frame.
    let turned = matches!(rotation, 90 | 180 | 270);
    if turned {
        drawn.content.save_state();
        drawn.content.transform(frame.matrix.map(n));
    }
    let (x, y) = if turned { (0.0, 0.0) } else { (rect.x0, rect.y0) };
    let mut pen = Pen {
        c: &mut drawn.content,
        x,
        y,
    };
    paint.color_or(DeviceColor::Rgb(0.0, 0.0, 1.0)).fill(pen.c);
    let mid = w / 2.0;
    // Each side bows in a little from the straight line to the apex.
    pen.move_to(0.0, 0.0);
    pen.curve_to(mid * 0.55, caret_h * 0.2, mid * 0.85, caret_h * 0.6, mid, caret_h);
    pen.curve_to(mid * 1.15, caret_h * 0.6, mid * 1.45, caret_h * 0.2, w, 0.0);
    pen.c.close_path();
    pen.c.fill_nonzero();
    if paragraph {
        let blue = paint.color_or(DeviceColor::Rgb(0.0, 0.0, 1.0));
        blue.stroke(pen.c);
        pen.c.set_line_width(n((w / 12.0).max(0.3)));
        let side = (h / 2.0).min(w);
        pilcrow(&mut pen, mid - side / 2.0, h / 2.0, side);
    }
    if turned {
        drawn.content.restore_state();
    }
    drawn
}

/// A paragraph sign in the `size`-point square at `(x, y)`: a filled bowl and two stems.
fn pilcrow(pen: &mut Pen<'_>, x: f64, y: f64, size: f64) {
    let at = |fx: f64, fy: f64| (x + fx * size, y + fy * size);
    let r = size * 0.22;
    let (cx, cy) = at(0.42, 0.75);
    pen.circle(cx, cy, r);
    pen.c.fill_nonzero();
    let (sx, top) = at(0.6, 0.97);
    let (tx, bottom) = at(0.82, 0.0);
    let (bx, _) = at(0.42, 0.0);
    pen.move_to(bx, top);
    pen.line_to(tx, top);
    pen.move_to(sx, top);
    pen.line_to(sx, bottom);
    pen.move_to(tx, top);
    pen.line_to(tx, bottom);
    pen.c.stroke();
}

/// Draws in an icon's own coordinates, offset to its corner.
struct Pen<'c> {
    c: &'c mut Content,
    x: f64,
    y: f64,
}

impl Pen<'_> {
    fn move_to(&mut self, x: f64, y: f64) {
        self.c.move_to(n(self.x + x), n(self.y + y));
    }

    fn line_to(&mut self, x: f64, y: f64) {
        self.c.line_to(n(self.x + x), n(self.y + y));
    }

    fn curve_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64) {
        self.c.cubic_to(
            n(self.x + x1),
            n(self.y + y1),
            n(self.x + x2),
            n(self.y + y2),
            n(self.x + x3),
            n(self.y + y3),
        );
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.c.rect(n(self.x + x), n(self.y + y), n(w), n(h));
    }

    /// A circle as four quarter Béziers.
    fn circle(&mut self, cx: f64, cy: f64, r: f64) {
        let k = r * KAPPA;
        self.move_to(cx + r, cy);
        self.curve_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
        self.curve_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
        self.curve_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
        self.curve_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
        self.c.close_path();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAINT: Paint = Paint {
        color: None,
        opacity: 1.0,
        intent: None,
    };

    fn text(drawn: Drawn) -> String {
        String::from_utf8(drawn.content()).unwrap()
    }

    #[test]
    fn every_icon_fills_and_outlines_its_square() {
        for icon in [
            NoteIcon::Note,
            NoteIcon::Comment,
            NoteIcon::Key,
            NoteIcon::Help,
            NoteIcon::Paragraph,
            NoteIcon::NewParagraph,
            NoteIcon::Insert,
        ] {
            let drawn = text(note_icon(icon, 100.0, 200.0, &PAINT));
            assert!(drawn.contains("\nB"), "{icon:?} draws no outlined shape");
        }
    }

    #[test]
    fn an_icon_is_drawn_at_its_corner() {
        assert!(text(note_icon(NoteIcon::Insert, 100.0, 200.0, &PAINT)).contains("110 218 m"));
    }

    #[test]
    fn an_icon_in_a_cmyk_file_paints_in_cmyk() {
        let paint = Paint {
            intent: Some(laminapdf_ops::IntentSpace::Cmyk),
            ..PAINT
        };
        let drawn = text(note_icon(NoteIcon::Note, 0.0, 0.0, &paint));
        assert!(drawn.contains(" k\n") && drawn.contains(" K\n") && !drawn.contains("rg"));
    }

    #[test]
    fn every_attachment_icon_draws_in_its_square() {
        for icon in [
            AttachmentIcon::Paperclip,
            AttachmentIcon::PushPin,
            AttachmentIcon::Graph,
            AttachmentIcon::Tag,
        ] {
            let drawn = attachment_icon(icon, 100.0, 200.0, &PAINT);
            assert_eq!(drawn.bbox, UserSpaceRect::from_corners(100.0, 200.0, 120.0, 220.0));
            assert!(text(drawn).contains("\nS"), "{icon:?} strokes nothing");
        }
    }

    #[test]
    fn a_caret_meets_at_the_top_middle_of_its_rect() {
        let rect = UserSpaceRect::from_corners(10.0, 100.0, 20.0, 110.0);
        assert!(text(caret(CaretSymbol::None, rect, 0, &PAINT)).contains(" 15 110 c"));
    }

    #[test]
    fn a_caret_on_a_turned_page_is_drawn_in_the_turned_frame() {
        let rect = UserSpaceRect::from_corners(10.0, 100.0, 20.0, 130.0);
        let drawn = text(caret(CaretSymbol::None, rect, 90, &PAINT));
        // The frame is 30 wide and 10 high, put on the box turned a quarter: its top lies on x = 10.
        assert!(drawn.contains("0 1 -1 0 20 100 cm"), "{drawn}");
        assert!(drawn.contains(" 15 10 c"), "{drawn}");
    }

    #[test]
    fn a_paragraph_caret_adds_the_sign_above() {
        let rect = UserSpaceRect::from_corners(10.0, 100.0, 20.0, 110.0);
        let drawn = text(caret(CaretSymbol::Paragraph, rect, 0, &PAINT));
        assert!(drawn.contains(" 15 105 c") && drawn.ends_with('S'));
    }
}
