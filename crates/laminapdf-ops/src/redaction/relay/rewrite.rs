//! The removal the content IR applies once lines are laid out again: each text object written
//! again, the replacement text that went with a removed glyph, the operators no reader knows.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, Operator, PlacedText, Removal, ShownGlyph};

use super::layout::V;
use super::{Places, Split};
use crate::error::{Error, Result};

/// The glyphs `members` (a text object's, in order) as the content IR rewrites them, straight
/// from what the extractor read: each code with its width, and whether word spacing applies to
/// it (the single-byte code 32, §9.3.3). `None` for vertical text, which isn't laid out on a
/// line.
pub(crate) fn shown(glyphs: &[laminapdf_text::Glyph], members: &[usize]) -> Option<Vec<ShownGlyph>> {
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

/// What the page's content loses: every glyph of `gone` (what the marks took, and the white
/// space between two removed stretches), the lines laid out again (`moved`), the replacement
/// text of the marked content holding a removed glyph, and the operators the syntax doesn't
/// know.
pub(crate) fn removal(
    ir: &ContentOps,
    text: &laminapdf_text::PageText,
    places: &Places,
    gone: &BTreeSet<usize>,
    moved: &BTreeMap<usize, V>,
    splits: &BTreeMap<usize, Split>,
    index: usize,
) -> Result<Removal> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let mut removal = Removal::new();
    // Operators the syntax doesn't know: outside every object they go; inside a text object,
    // the object is written again without them.
    let owner = crate::content::object_owners(ir);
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
        let members = places.members(k);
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
                    if gone.contains(&g) {
                        gone_operators.extend(places.of(g).operator);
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
            gone_operators.extend(members.iter().filter_map(|&g| places.of(g).operator));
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
