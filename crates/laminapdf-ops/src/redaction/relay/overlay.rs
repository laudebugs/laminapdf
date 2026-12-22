//! The overlay applying draws (E12 plan §3.7): a content stream of its own, appended to the
//! page's `/Contents` and tagged as an `Artifact`, filling each box in the mark's `/IC` colour
//! and writing its `/OverlayText` in Helvetica, once or (`/Repeat`) across the box. Another
//! tool's `/RO` form is never drawn: it can hold anything.

use laminapdf_content::PaintColour;
use laminapdf_syntax::{Name, Object, PdfString};

use super::layout::V;
use crate::annot::RedactLook;

/// A box to fill: its corners in the page's default user space, in order around it, and how
/// it is filled.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlayBox {
    pub(crate) corners: [V; 4],
    pub(crate) look: RedactLook,
    /// A colour filling it in place of `look`'s: a cover's own, in its own colour space, for
    /// the hidden-content strip, so a gray or CMYK page gains no RGB.
    pub(crate) colour: Option<PaintColour>,
}

/// How a box over a gap is filled: the look of the mark that took the gap's first glyph, or the
/// cover the strip replaces there, with its colour.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct BoxLook {
    pub(crate) mark: RedactLook,
    pub(crate) colour: Option<PaintColour>,
}

/// How many decimal places the overlay's numbers keep.
const PLACES: u8 = 3;

/// A number as content writes it.
fn n(v: f64) -> Vec<u8> {
    Object::rounded(v, PLACES).to_bytes()
}

/// Appends the operator `keyword` with `operands`, one line each.
fn line(out: &mut Vec<u8>, operands: &[Vec<u8>], keyword: &str) {
    for operand in operands {
        out.extend_from_slice(operand);
        out.push(b' ');
    }
    out.extend_from_slice(keyword.as_bytes());
    out.push(b'\n');
}

/// The overlay text as Helvetica's `WinAnsiEncoding` codes show it: printable ASCII as it is, anything
/// else as `?`.
fn encoded(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| {
            u8::try_from(c)
                .ok()
                .filter(|b| (0x20..0x7f).contains(b))
                .unwrap_or(b'?')
        })
        .collect()
}

/// About how wide one character of Helvetica is, in ems: enough to repeat the text across a
/// box, which clips what reaches past it.
const CHARACTER: f64 = 0.55;

/// The overlay stream for `boxes`, `font` naming Helvetica in the page's resources when any box
/// has overlay text. Empty when there is nothing to draw.
pub(crate) fn overlay(boxes: &[OverlayBox], font: Option<&Name>) -> Vec<u8> {
    if boxes.is_empty() {
        return Vec::new();
    }
    let mut out = b"/Artifact BMC\nq\n".to_vec();
    for b in boxes {
        fill(&mut out, b);
        path(&mut out, &b.corners);
        line(&mut out, &[], "f");
        if let (Some(text), Some(font)) = (b.look.overlay_text.as_deref(), font) {
            text_in(&mut out, b, text, font);
        }
    }
    out.extend_from_slice(b"Q\nEMC\n");
    out
}

/// Sets the box's fill colour: its own colour when it has one, else its look's RGB.
fn fill(out: &mut Vec<u8>, overlay_box: &OverlayBox) {
    match overlay_box.colour {
        Some(PaintColour::Gray(g)) => line(out, &[n(g)], "g"),
        Some(PaintColour::Rgb(r, g, bl)) => line(out, &[n(r), n(g), n(bl)], "rg"),
        Some(PaintColour::Cmyk(c, m, y, k)) => line(out, &[n(c), n(m), n(y), n(k)], "k"),
        _ => {
            let channel = |v: u8| n(f64::from(v) / 255.0);
            let fill = overlay_box.look.fill;
            line(out, &[channel(fill.r), channel(fill.g), channel(fill.b)], "rg");
        }
    }
}

/// The box's outline as a closed path.
fn path(out: &mut Vec<u8>, corners: &[V; 4]) {
    for (k, [x, y]) in corners.iter().enumerate() {
        line(out, &[n(*x), n(*y)], if k == 0 { "m" } else { "l" });
    }
    line(out, &[], "h");
}

/// The overlay text inside the box, clipped to it, white on a dark fill and black on a light
/// one, in the box's own direction: along its first edge, from its first corner.
fn text_in(out: &mut Vec<u8>, b: &OverlayBox, text: &str, font: &Name) {
    let [c0, c1, _, c3] = b.corners;
    let along = [c1[0] - c0[0], c1[1] - c0[1]];
    let up = [c3[0] - c0[0], c3[1] - c0[1]];
    let (width, height) = (along[0].hypot(along[1]), up[0].hypot(up[1]));
    if width <= 1e-6 || height <= 1e-6 {
        return;
    }
    let size = height * 0.7;
    let codes = encoded(text);
    let one = CHARACTER * size * f64::from(u32::try_from(codes.len()).unwrap_or(u32::MAX).max(1));
    // Whole copies across the box, with a space between, and one more for the clip to cut.
    let each = one + CHARACTER * size;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive count, clamped"
    )]
    let times = if b.look.repeat {
        ((width / each).ceil() as usize).clamp(1, 64)
    } else {
        1
    };
    let mut shown = codes.clone();
    for _ in 1..times {
        shown.push(b' ');
        shown.extend_from_slice(&codes);
    }
    let fill = b.look.fill;
    let luminance = 0.2126 * f64::from(fill.r) + 0.7152 * f64::from(fill.g) + 0.0722 * f64::from(fill.b);
    let ink = if luminance < 128.0 { "1" } else { "0" };
    out.extend_from_slice(b"q\n");
    path(out, &b.corners);
    line(out, &[], "W n");
    line(out, &[ink.as_bytes().to_vec()], "g");
    line(out, &[], "BT");
    line(out, &[Object::Name(font.clone()).to_bytes(), n(size)], "Tf");
    let (ax, ay) = (along[0] / width, along[1] / width);
    let (ux, uy) = (up[0] / height, up[1] / height);
    let lift = (height - size) / 2.0 + 0.2 * size;
    let start = [c0[0] + ux * lift + ax * 0.1 * size, c0[1] + uy * lift + ay * 0.1 * size];
    line(out, &[n(ax), n(ay), n(ux), n(uy), n(start[0]), n(start[1])], "Tm");
    line(out, &[Object::String(PdfString::literal(shown)).to_bytes()], "Tj");
    line(out, &[], "ET");
    out.extend_from_slice(b"Q\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgb;

    fn look(text: Option<&str>, repeat: bool) -> RedactLook {
        RedactLook {
            fill: Rgb::new(0, 0, 0),
            overlay_text: text.map(str::to_owned),
            repeat,
        }
    }

    #[test]
    fn a_box_is_filled_inside_an_artifact() {
        let boxes = [OverlayBox {
            corners: [[10.0, 20.0], [30.0, 20.0], [30.0, 32.0], [10.0, 32.0]],
            look: look(None, false),
            colour: None,
        }];
        let bytes = String::from_utf8(overlay(&boxes, None)).unwrap_or_default();
        assert_eq!(
            bytes,
            "/Artifact BMC\nq\n0 0 0 rg\n10 20 m\n30 20 l\n30 32 l\n10 32 l\nh\nf\nQ\nEMC\n"
        );
    }

    #[test]
    fn overlay_text_is_drawn_white_on_black_and_repeated_when_asked() {
        let boxes = [OverlayBox {
            corners: [[0.0, 0.0], [200.0, 0.0], [200.0, 10.0], [0.0, 10.0]],
            look: look(Some("Redacted é"), true),
            colour: None,
        }];
        let font = Name::new("Ft1");
        let bytes = String::from_utf8(overlay(&boxes, Some(&font))).unwrap_or_default();
        assert!(bytes.contains("1 g\nBT\n/Ft1 7 Tf\n"), "{bytes}");
        assert!(bytes.contains("(Redacted ? Redacted ?"), "{bytes}");
        assert!(bytes.contains("W n\n"), "{bytes}");
    }

    #[test]
    fn a_box_of_its_own_colour_keeps_that_colour_space() {
        let boxes = [OverlayBox {
            corners: [[10.0, 20.0], [30.0, 20.0], [30.0, 32.0], [10.0, 32.0]],
            look: look(None, false),
            colour: Some(PaintColour::Cmyk(0.0, 0.0, 0.0, 1.0)),
        }];
        let bytes = String::from_utf8(overlay(&boxes, None)).unwrap_or_default();
        assert!(bytes.contains("q\n0 0 0 1 k\n10 20 m\n"), "{bytes}");
    }

    #[test]
    fn nothing_to_draw_writes_nothing() {
        assert_eq!(overlay(&[], None), Vec::<u8>::new());
    }
}
