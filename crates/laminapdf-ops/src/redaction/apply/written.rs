//! What a page's plan writes: the boxes the marks keep beside the gaps, and the removal the
//! content IR applies (each text object written again, the replacement text that went with a
//! removed glyph, the operators no reader knows).

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, Operator, PlacedText, Removal, ShownGlyph};
use laminapdf_model::PointPt;

use super::super::Selector;
use super::super::geometry::{Quad, overlaps, subtract};
use super::layout::V;
use super::overlay::OverlayBox;
use super::{Places, Split};
use crate::annot::Redact;
use crate::error::{Error, Result};

/// How near, in points, a piece of an area mark may come to a band and still touch it.
const TOUCH: f64 = 0.5;

/// The boxes the marks keep on their own: the parts of area marks outside the bands of the
/// lines that lost text (a band reaches across the page, so a box edge never falls where the
/// removed text ended), and the quads of a text mark that took no visible text.
pub(super) fn area_boxes(
    selector: &Selector,
    quads: &[(Quad, bool, usize)],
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
    for (quad, is_area, m) in quads {
        let Some(mark) = marks.get(*m) else { continue };
        if *is_area {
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
                });
            }
        } else {
            let took_visible = taken.iter().any(|&g| {
                text.glyphs
                    .get(g)
                    .is_some_and(|t| !t.invisible && overlaps(&t.quad.map(|p| (p.x.get(), p.y.get())), quad))
            });
            if !took_visible {
                out.push(OverlayBox {
                    corners: quad.map(to_user),
                    look: mark.look.clone(),
                });
            }
        }
    }
    out
}

/// The glyphs `members` (a text object's, in order) as the content IR rewrites them, straight
/// from what the extractor read: each code with its width, and whether word spacing applies to
/// it (the single-byte code 32, §9.3.3). `None` for vertical text, which isn't laid out on a
/// line.
pub(super) fn shown(glyphs: &[laminapdf_text::Glyph], members: &[usize]) -> Option<Vec<ShownGlyph>> {
    members
        .iter()
        .map(|&g| {
            let glyph = glyphs.get(g).filter(|glyph| !glyph.vertical)?;
            let code = glyph.code;
            Some(ShownGlyph::new(
                code.value,
                code.len,
                glyph.width,
                code.len == 1 && code.value == 32,
            ))
        })
        .collect()
}

/// What the page's content loses: every taken glyph, the lines laid out again, the replacement
/// text of the marked content holding a removed glyph, and the operators the syntax doesn't
/// know.
pub(super) fn removal(
    ir: &ContentOps,
    text: &laminapdf_text::PageText,
    places: &Places,
    taken: &BTreeSet<usize>,
    moved: &BTreeMap<usize, V>,
    splits: &BTreeMap<usize, Split>,
    index: usize,
) -> Result<Removal> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let mut removal = Removal::new();
    // Operators the syntax doesn't know: outside every object they go; inside a text object,
    // the object is written again without them.
    let mut owner = vec![None; ir.operators().len()];
    for (k, object) in ir.objects().iter().enumerate() {
        for slot in owner.get_mut(object.operators()).unwrap_or_default() {
            *slot = Some(k);
        }
    }
    let mut rewritten: BTreeSet<usize> = splits.keys().copied().collect();
    for (i, op) in ir.operators().iter().enumerate() {
        if matches!(op.operator(), Operator::Unknown(_)) {
            match owner.get(i).copied().flatten() {
                Some(k) if ir.objects().get(k).is_some_and(|o| o.kind() == ContentObjectKind::Text) => {
                    rewritten.insert(k);
                }
                Some(_) => return Err(incomplete("it holds operators no reader knows inside a drawing")),
                None => {
                    removal.operators.insert(i);
                }
            }
        }
    }
    let mut gone_operators: BTreeSet<usize> = BTreeSet::new();
    for k in rewritten {
        let Some(object) = ir.objects().get(k) else { continue };
        let members = places.members.get(&k).map(Vec::as_slice).unwrap_or_default();
        let shown = match splits.get(&k) {
            Some(Some((shown, _))) => Some(shown.clone()),
            Some(None) => None,
            None => {
                let shown = shown(&text.glyphs, members);
                if shown.is_none() {
                    return Err(incomplete(
                        "it holds operators no reader knows in text it can't rewrite",
                    ));
                }
                shown
            }
        };
        let rewrite = if let Some(shown) = shown {
            let targets = members
                .iter()
                .map(|&g| {
                    if taken.contains(&g) {
                        gone_operators.extend(places.operator.get(g).copied().flatten());
                        None
                    } else if let Some(at) = moved.get(&g) {
                        Some(*at)
                    } else {
                        text.glyphs.get(g).map(|t| [t.origin.x, t.origin.y])
                    }
                })
                .collect();
            PlacedText::new(shown, targets)
        } else {
            gone_operators.extend(
                members
                    .iter()
                    .filter_map(|&g| places.operator.get(g).copied().flatten()),
            );
            PlacedText::emptied()
        };
        removal.placed.insert(object.id(), rewrite);
    }
    // The replacement text of marked content that held a removed glyph could carry it.
    for (k, seq) in ir.marked().iter().enumerate() {
        let end = seq.end.unwrap_or(usize::MAX);
        if gone_operators.range(seq.begin..=end).next().is_some() {
            removal.cleared.insert(k);
        }
    }
    Ok(removal)
}
