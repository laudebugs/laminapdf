//! Redaction's text rewrite (E12 plan §3.2), which applying redactions and the hidden-content
//! strip's covered text both use: a text object written again with every glyph it keeps drawn at
//! an absolute place of the caller's choosing (its own `Tm`), and nothing that moved the pen kept (no `Td`, `TD`, `T*`,
//! `TJ` number, `Tc` or `Tw`), so no number left in the object can encode the width of what
//! went.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_model::Matrix;
use laminapdf_syntax::{Object, PdfString};

use super::edits::op;
use super::text::{Piece, Spacing, pieces, shows};
use super::{ContentObjectId, ContentObjectKind, ContentOp, ContentOps, NotEditable, ShownGlyph};
use crate::operator::Operator;

/// How a text object is written again for a redaction ([`Removal::placed`](super::Removal)).
///
/// Added in 0.10.0.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PlacedText {
    /// Every glyph the object shows, in order, as [`ContentOps::rewrite_text`] takes them.
    /// Empty: every show operator goes, whatever it shows (for text whose codes can't be read
    /// glyph by glyph).
    pub glyphs: Vec<ShownGlyph>,
    /// For each glyph, where its origin goes in the page's default user space (the space
    /// `laminapdf-text`'s glyph origins are in), or `None` when it goes.
    pub targets: Vec<Option<[f64; 2]>>,
}

impl PlacedText {
    /// The glyphs `glyphs`, each drawn at its target or taken out.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub const fn new(glyphs: Vec<ShownGlyph>, targets: Vec<Option<[f64; 2]>>) -> Self {
        Self { glyphs, targets }
    }

    /// Every show operator of the object goes.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub const fn emptied() -> Self {
        Self {
            glyphs: Vec::new(),
            targets: Vec::new(),
        }
    }
}

/// How many decimal places the written `Tm` translations keep: a ten-thousandth of a text-space
/// unit, below what a viewer draws and above the noise of the sums that placed the glyph.
const PLACES: u8 = 4;

impl ContentOps {
    /// How far each glyph of the text object would move the pen with no character or word
    /// spacing and no `TJ` number (its width times the font size and horizontal scaling), as a
    /// vector in the page's default user space: what a redaction lays a line out with.
    ///
    /// # Errors
    /// [`NotEditable::ContentUnreadable`] when the object isn't a recorded text object, or its
    /// show operators' codes don't match `glyphs`.
    ///
    /// Added in 0.10.0.
    pub fn natural_advances(&self, id: ContentObjectId, glyphs: &[ShownGlyph]) -> Result<Vec<[f64; 2]>, NotEditable> {
        let object = self.object(id).ok_or(NotEditable::ContentUnreadable)?;
        if object.kind != ContentObjectKind::Text {
            return Err(NotEditable::ContentUnreadable);
        }
        let ops = self.ops.get(object.operators()).unwrap_or_default();
        let state = self.state_of(id)?;
        let ctm = state.ctm;
        let mut spacing = Spacing::of(&state.text);
        let mut linear = Matrix::IDENTITY;
        let mut next = 0;
        let mut out = Vec::with_capacity(glyphs.len());
        for original in ops {
            spacing.update(&original.keyword, &original.operands);
            match &original.keyword[..] {
                b"BT" => linear = Matrix::IDENTITY,
                b"Tm" => linear = linear_of(original).unwrap_or(linear),
                keyword if shows(keyword) => {
                    for piece in pieces(original, glyphs, &mut next)? {
                        if let Piece::Glyph(i) = piece {
                            let width = glyphs.get(i).map_or(0.0, |g| g.width);
                            out.push(natural_step(width, spacing, &linear, &ctm));
                        }
                    }
                }
                _ => {}
            }
        }
        if next != glyphs.len() {
            return Err(NotEditable::ContentUnreadable);
        }
        Ok(out)
    }

    /// The text object written again as `placed` says: each glyph kept is drawn at its target, a
    /// `Tm` putting the origin of the first of a run there and the rest following at their
    /// natural advance (no spacing) where that is where their targets are; each other glyph, every `TJ` number and every
    /// operator that moves the pen or spaces the glyphs (`Td`, `TD`, `T*`, `Tm`, `Tc`, `Tw`, the
    /// moves and spacing of `'` and `"`) goes, `TD`'s leading kept as `TL`. Operators the
    /// content stream syntax doesn't know (inside `BX … EX`) go too, since nothing can say what
    /// they draw. The object starts with `0 Tc 0 Tw` when it inherits spacing, and leaves both
    /// at 0. The marked-content operators `dropped` names go, and those `rewritten` names are
    /// written as given.
    ///
    /// # Errors
    /// [`NotEditable::ClippingPath`] for text that clips; [`NotEditable::ContentUnreadable`]
    /// when the object isn't a recorded text object, `targets` and `glyphs` differ in length,
    /// the codes don't match, or its transformation can't be inverted.
    pub(super) fn placed_text(
        &self,
        id: ContentObjectId,
        placed: &PlacedText,
        dropped: &BTreeSet<usize>,
        rewritten: &BTreeMap<usize, ContentOp>,
    ) -> Result<Vec<ContentOp>, NotEditable> {
        let object = self.object(id).ok_or(NotEditable::ContentUnreadable)?;
        let emptied = placed.glyphs.is_empty();
        if object.kind != ContentObjectKind::Text || placed.targets.len() != placed.glyphs.len() {
            return Err(NotEditable::ContentUnreadable);
        }
        let first = object.operators().start;
        let ops = self.own_ops(id)?;
        let state = self.state_of(id)?;
        let to_text = state.ctm.invert().ok_or(NotEditable::ContentUnreadable)?;
        let inherits_spacing = state.text.char_spacing != 0.0 || state.text.word_spacing != 0.0;
        let mut linear = Matrix::IDENTITY;
        let mut rise = state.text.rise;
        let mut spacing = Spacing::of(&state.text);
        let mut next = 0;
        let mut out = Vec::with_capacity(ops.len() + 2 * placed.glyphs.len());
        let mut run: Option<Run> = None;
        for (k, original) in ops.into_iter().enumerate() {
            let keyword = original.keyword.clone();
            spacing.update(&keyword, &original.operands);
            let shown = shows(&keyword);
            if !shown {
                // Anything else between two glyphs may change how the next is drawn.
                flush(&mut run, &mut out);
            }
            if dropped.contains(&(first + k)) && super::remove::marks(&keyword) {
                continue;
            }
            if let Some(kept) = rewritten.get(&(first + k)) {
                out.push(kept.clone());
                continue;
            }
            match &keyword[..] {
                b"BT" => {
                    linear = Matrix::IDENTITY;
                    out.push(original);
                    if inherits_spacing {
                        out.push(op(b"Tc", vec![Object::Integer(0)]));
                        out.push(op(b"Tw", vec![Object::Integer(0)]));
                    }
                }
                b"Tm" => linear = linear_of(&original).unwrap_or(linear),
                b"Td" | b"T*" | b"Tc" | b"Tw" => {}
                b"TD" => {
                    if let Some(ty) = original.operands.get(1).and_then(Object::as_f64) {
                        out.push(op(b"TL", vec![Object::number(-ty)]));
                    }
                }
                b"Ts" => {
                    rise = original.operands.first().and_then(Object::as_f64).unwrap_or(rise);
                    out.push(original);
                }
                _ if shown => {
                    if emptied {
                        continue;
                    }
                    for piece in pieces(&original, &placed.glyphs, &mut next)? {
                        let Piece::Glyph(i) = piece else { continue };
                        let (Some(glyph), Some(Some(target))) = (placed.glyphs.get(i), placed.targets.get(i)) else {
                            continue;
                        };
                        // Where the glyph after this one lands with no spacing.
                        let [dx, dy] = natural_step(glyph.width, spacing, &linear, &state.ctm);
                        let after = [target[0] + dx, target[1] + dy];
                        if let Some(open) = &mut run
                            && (open.expected[0] - target[0]).abs() <= RUN_SLACK
                            && (open.expected[1] - target[1]).abs() <= RUN_SLACK
                        {
                            open.bytes.extend(glyph.bytes());
                            open.expected = after;
                            continue;
                        }
                        flush(&mut run, &mut out);
                        let (tx, ty) = to_text.apply(target[0], target[1]);
                        let matrix = [
                            Object::number(linear.a),
                            Object::number(linear.b),
                            Object::number(linear.c),
                            Object::number(linear.d),
                            Object::rounded(tx - linear.c * rise, PLACES),
                            Object::rounded(ty - linear.d * rise, PLACES),
                        ];
                        out.push(op(b"Tm", matrix.to_vec()));
                        run = Some(Run {
                            expected: after,
                            bytes: glyph.bytes(),
                        });
                    }
                }
                _ if matches!(original.operator(), Operator::Unknown(_)) => {}
                _ => out.push(original),
            }
        }
        flush(&mut run, &mut out);
        if !emptied && next != placed.glyphs.len() {
            return Err(NotEditable::ContentUnreadable);
        }
        Ok(out)
    }

    /// The objects after the first of `placed` that are drawn with character or word spacing
    /// (text, or a form whose text inherits it), each written with `Tc` and `Tw` set to what the
    /// content gave it before: a rewritten object leaves both at 0, where the original may have
    /// left the values of the line it drew.
    pub(super) fn spacing_kept(
        &self,
        placed: &BTreeSet<ContentObjectId>,
        edited: &BTreeSet<ContentObjectId>,
    ) -> Vec<(usize, Vec<ContentOp>)> {
        let Some(start) = self
            .objects
            .iter()
            .filter(|o| placed.contains(&o.id))
            .map(|o| o.ops.start)
            .min()
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            if object.ops.start <= start || edited.contains(&object.id) {
                continue;
            }
            let Some(state) = object.state() else { continue };
            let (tc, tw) = (state.text.char_spacing, state.text.word_spacing);
            if tc == 0.0 && tw == 0.0 {
                continue;
            }
            let spacing = [op(b"Tc", vec![Object::number(tc)]), op(b"Tw", vec![Object::number(tw)])];
            let ops = self.ops.get(object.operators()).unwrap_or_default();
            let new: Vec<ContentOp> = match object.kind {
                // Inside the text object, after its `BT`.
                ContentObjectKind::Text => ops
                    .iter()
                    .take(1)
                    .cloned()
                    .chain(spacing)
                    .chain(ops.iter().skip(1).cloned())
                    .collect(),
                ContentObjectKind::Form | ContentObjectKind::XObject => {
                    spacing.into_iter().chain(ops.iter().cloned()).collect()
                }
                _ => continue,
            };
            out.push((index, new));
        }
        out
    }
}

/// How far a glyph `width` thousandths wide moves the pen with no spacing (its width at the font
/// size and horizontal scaling), through the text matrix's linear part `linear` and the
/// transformation `ctm`: a vector in the page's default user space.
fn natural_step(width: f64, spacing: Spacing, linear: &Matrix, ctm: &Matrix) -> [f64; 2] {
    let along = width / 1000.0 * spacing.size * spacing.scaling;
    let (x, y) = (linear.a * along, linear.b * along);
    [ctm.a * x + ctm.c * y, ctm.b * x + ctm.d * y]
}

/// How far, in user-space units, a glyph's target may be from where the glyph before it left
/// the pen and still be drawn in the same string: far below what a viewer shows.
const RUN_SLACK: f64 = 1e-3;

/// Glyphs drawn one after another at their natural advance, after one `Tm`.
struct Run {
    /// Where the next glyph lands if it follows.
    expected: [f64; 2],
    bytes: Vec<u8>,
}

/// Writes the open run, if any, as one `Tj`.
fn flush(run: &mut Option<Run>, out: &mut Vec<ContentOp>) {
    if let Some(run) = run.take() {
        let string = PdfString {
            bytes: run.bytes,
            format: laminapdf_syntax::StringFormat::Hex,
        };
        out.push(op(b"Tj", vec![Object::String(string)]));
    }
}

/// A `Tm`'s linear part, its translation dropped.
fn linear_of(tm: &ContentOp) -> Option<Matrix> {
    let values: Vec<f64> = tm.operands.iter().filter_map(Object::as_f64).collect();
    let mut m = Matrix::from_slice(&values)?;
    (m.e, m.f) = (0.0, 0.0);
    Some(m)
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
