//! Taking content out of an owner in one pass ([`ContentOps::remove_content`]): whole objects,
//! glyphs of text objects and the marked-content operators around them, for a caller that
//! removes many things at once (the sanitiser's hidden content) and must not pay one splice of
//! the whole operator list for each.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_syntax::Object;

use super::edits::leaked_state;
use super::{ContentObjectId, ContentOp, ContentOps, NotEditable, ShownGlyph, Splice};

/// What [`ContentOps::remove_content`] takes out.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct Removal {
    /// Objects to delete: their operators go and the state they leave behind is written where
    /// they were, as [`ContentOps::delete`] does, with the marked-content sequences that hold
    /// nothing else.
    pub objects: BTreeSet<ContentObjectId>,
    /// Text objects that lose some of their glyphs: every glyph the object shows, as
    /// [`ContentOps::rewrite_text`] takes them, and for each whether it goes. A glyph that goes
    /// becomes a `TJ` number as wide as its advance, so everything after it stays where it was.
    pub glyphs: BTreeMap<ContentObjectId, (Vec<ShownGlyph>, Vec<bool>)>,
    /// Marked-content sequences, as indices into [`ContentOps::marked`], whose `BMC` or `BDC`
    /// and `EMC` go; what they hold stays unless it is named above.
    pub sequences: BTreeSet<usize>,
    /// Operators outside every object, as indices into [`ContentOps::operators`], that go: a
    /// text show outside a text object, a marked point (`MP`, `DP`) with its property list, a
    /// path-painting operator whose path an earlier object began (written as `n`, which ends the
    /// path without painting it, so the path doesn't join the next one). One inside an object is
    /// left alone.
    ///
    /// Added in 0.7.0.
    pub operators: BTreeSet<usize>,
    /// Marked-content sequences, as indices into [`ContentOps::marked`], whose inline property
    /// list loses its replacement text (`/ActualText`, `/Alt`, `/E`): what they hold stays in
    /// part, and the text could carry the part that goes. One whose `BDC` lies in an object that
    /// stays as it is is left alone.
    ///
    /// Added in 0.7.0.
    pub cleared: BTreeSet<usize>,
    /// Text objects written again for a redaction (E12 plan §3.2): every glyph each keeps
    /// drawn at its own absolute place, nothing left that moved the pen or spaced the glyphs.
    /// Objects after the first of them that inherit character or word spacing set it again
    /// themselves, since a rewritten object leaves both at 0.
    ///
    /// Added in 0.9.0.
    #[cfg(laminapdf_unstable_redaction)]
    pub placed: BTreeMap<ContentObjectId, super::PlacedText>,
}

impl Removal {
    /// Nothing to remove yet.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether it names nothing.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
            && self.glyphs.is_empty()
            && self.sequences.is_empty()
            && self.operators.is_empty()
            && self.cleared.is_empty()
            && placed_empty(self)
    }
}

#[cfg(laminapdf_unstable_redaction)]
fn placed_empty(removal: &Removal) -> bool {
    removal.placed.is_empty()
}

#[cfg(not(laminapdf_unstable_redaction))]
const fn placed_empty(_: &Removal) -> bool {
    true
}

/// Whether the keyword paints the current path (§8.5.3).
fn paints(keyword: &[u8]) -> bool {
    matches!(keyword, b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*")
}

/// Whether the keyword opens, closes or marks marked content.
pub(super) fn marks(keyword: &[u8]) -> bool {
    matches!(keyword, b"BMC" | b"BDC" | b"EMC" | b"MP" | b"DP")
}

impl ContentOps {
    /// Why [`ContentOps::remove_content`] would leave the object as it is when asked to delete
    /// it, or `None` when it can go: it clips what follows ([`NotEditable::ClippingPath`]).
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn removal_refusal(&self, id: ContentObjectId) -> Option<NotEditable> {
        self.own_ops(id).err()
    }

    /// Why [`ContentOps::remove_content`] would leave the text object as it is when asked to
    /// take out the glyphs `gone` marks among `glyphs` (see [`Removal::glyphs`]), or `None`
    /// when it can.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn glyph_refusal(&self, id: ContentObjectId, glyphs: &[ShownGlyph], gone: &[bool]) -> Option<NotEditable> {
        self.blanked(id, glyphs, gone, &BTreeSet::new(), &BTreeMap::new()).err()
    }

    /// The `BDC`s of `removal`'s cleared sequences, written again without the replacement
    /// text in their inline property lists.
    fn cleared_lists(&self, removal: &Removal) -> BTreeMap<usize, ContentOp> {
        removal
            .cleared
            .iter()
            .filter_map(|&i| self.marked.get(i))
            .filter_map(|m| {
                let op = self.ops.get(m.begin)?;
                let mut operands = op.operands.clone();
                let Some(Object::Dict(list)) = operands.get_mut(1) else {
                    return None;
                };
                for key in ["ActualText", "Alt", "E"] {
                    list.remove(key);
                }
                Some((m.begin, ContentOp::new(op.operator(), operands)))
            })
            .collect()
    }

    /// What deleting `object` writes in its place: the state its operators leave behind, and,
    /// for a path, an `n`. Its painting operator ended whatever was pending before it (a subpath
    /// or a clip an earlier object began), and the `n` ends it the same way without painting,
    /// so the clip still clips and the next path starts afresh; with nothing pending, it does
    /// nothing.
    ///
    /// When a clip is pending (a `W` or `W*` since the last path ended), the path's own
    /// construction joins the clipping path, so it is kept, ended by the `n`: the clip is
    /// exactly what it was.
    fn left_behind(object: &super::ContentObject, ops: &[ContentOp], clip_pending: bool) -> Vec<ContentOp> {
        if object.kind != super::ContentObjectKind::Path {
            return leaked_state(ops);
        }
        let mut new: Vec<ContentOp> = if clip_pending {
            ops.iter().filter(|op| !paints(&op.keyword)).cloned().collect()
        } else {
            Vec::new()
        };
        new.push(super::edits::op(b"n", Vec::new()));
        new.extend(leaked_state(ops));
        new
    }

    /// The objects that start while a clip is pending: a `W` or `W*` came since the last
    /// operator that ended a path.
    fn clip_pending(&self) -> BTreeSet<ContentObjectId> {
        let starts: BTreeMap<usize, ContentObjectId> = self.objects.iter().map(|o| (o.ops.start, o.id)).collect();
        let mut pending = false;
        let mut out = BTreeSet::new();
        for (i, op) in self.ops.iter().enumerate() {
            if pending && let Some(&id) = starts.get(&i) {
                out.insert(id);
            }
            match &op.keyword[..] {
                b"W" | b"W*" => pending = true,
                b"n" => pending = false,
                keyword if paints(keyword) => pending = false,
                _ => {}
            }
        }
        out
    }

    /// Removes what `removal` names in one pass over the operators. An object that can't go is
    /// left as it is and listed with the reason: one that clips what follows
    /// ([`NotEditable::ClippingPath`]), or text whose glyphs don't match or whose state wasn't
    /// recorded ([`NotEditable::ContentUnreadable`]). A sequence's marked-content operators go
    /// only where no object that stays holds them.
    ///
    /// Added in 0.7.0.
    pub fn remove_content(&mut self, removal: &Removal) -> Vec<(ContentObjectId, NotEditable)> {
        let mut refused = Vec::new();
        // Each sequence's end by its begin, for the sequences that hold nothing but an object.
        let ends: BTreeMap<usize, Option<usize>> = self.marked.iter().map(|m| (m.begin, m.end)).collect();
        let dropped: BTreeSet<usize> = removal
            .sequences
            .iter()
            .filter_map(|&i| self.marked.get(i))
            .flat_map(|m| [Some(m.begin), m.end])
            .flatten()
            .filter(|&i| self.ops.get(i).is_some_and(|op| marks(&op.keyword)))
            .collect();
        let rewritten = self.cleared_lists(removal);
        let pending = self.clip_pending();
        let anchor = |ops: &Self, i: usize| ops.ops.get(i).map_or(ops.source.len(), |op| op.token_start);
        let mut edits: Vec<Splice> = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            let id = object.id;
            if removal.objects.contains(&id) {
                match self.own_ops(id) {
                    Ok(ops) => {
                        let mut range = object.ops.clone();
                        while let Some(start) = range.start.checked_sub(1)
                            && ends.get(&start) == Some(&Some(range.end))
                        {
                            range = start..range.end + 1;
                        }
                        let new = Self::left_behind(object, &ops, pending.contains(&id));
                        edits.push(Splice {
                            anchor: anchor(self, range.start),
                            range,
                            new,
                            keep: None,
                        });
                    }
                    Err(reason) => refused.push((id, reason)),
                }
            } else if let Some((glyphs, gone)) = removal.glyphs.get(&id) {
                match self.blanked(id, glyphs, gone, &dropped, &rewritten) {
                    Ok(new) => edits.push(Splice {
                        range: object.ops.clone(),
                        anchor: anchor(self, object.ops.start),
                        new,
                        keep: Some(index),
                    }),
                    Err(reason) => refused.push((id, reason)),
                }
            }
        }
        redaction_splices(self, removal, (&dropped, &rewritten), &mut edits, &mut refused);
        edits.sort_by_key(|e| e.range.start);
        let starts: Vec<usize> = edits.iter().map(|e| e.range.start).collect();
        let covered = |i: usize| {
            let k = starts.partition_point(|&s| s <= i);
            k.checked_sub(1)
                .and_then(|k| edits.get(k))
                .is_some_and(|e| e.range.contains(&i))
        };
        // An object that stays keeps the marked-content operators inside it.
        let mut ranges: Vec<std::ops::Range<usize>> = self.objects.iter().map(|o| o.ops.clone()).collect();
        ranges.sort_by_key(|r| r.start);
        let in_object = |i: usize| {
            let k = ranges.partition_point(|r| r.start <= i);
            k.checked_sub(1)
                .and_then(|k| ranges.get(k))
                .is_some_and(|r| r.contains(&i))
        };
        let lone: Vec<Splice> = dropped
            .iter()
            .chain(&removal.operators)
            .copied()
            .collect::<BTreeSet<usize>>()
            .into_iter()
            .filter(|&i| !covered(i) && !in_object(i))
            .filter_map(|i| {
                let op = self.ops.get(i)?;
                // A painting operator ends its path without painting it.
                let new = if paints(&op.keyword) {
                    vec![super::edits::op(b"n", Vec::new())]
                } else {
                    Vec::new()
                };
                Some(Splice {
                    range: i..i + 1,
                    anchor: anchor(self, i),
                    new,
                    keep: None,
                })
            })
            .collect();
        // A `BDC` outside every edit that only loses its replacement text is written again in
        // its place, so its sequence keeps its operators.
        let in_place: Vec<(usize, ContentOp)> = rewritten
            .into_iter()
            .filter(|(i, _)| !dropped.contains(i) && !covered(*i) && !in_object(*i))
            .collect();
        edits.extend(lone);
        for (i, op) in in_place {
            self.rewrite_operator(i, op);
        }
        self.splice_many(edits, &removal.sequences);
        refused
    }
}

/// A redaction's edits (`removal.placed`): each placed text object written again, or listed in
/// `refused` with the reason, and the objects after them that set their character and word
/// spacing again. `marked` is the marked-content operators that go and those written again.
#[cfg(laminapdf_unstable_redaction)]
fn redaction_splices(
    ir: &ContentOps,
    removal: &Removal,
    marked: (&BTreeSet<usize>, &BTreeMap<usize, ContentOp>),
    edits: &mut Vec<Splice>,
    refused: &mut Vec<(ContentObjectId, NotEditable)>,
) {
    let anchor = |i: usize| ir.ops.get(i).map_or(ir.source.len(), |op| op.token_start);
    for (index, object) in ir.objects.iter().enumerate() {
        let Some(placed) = removal.placed.get(&object.id) else {
            continue;
        };
        match ir.placed_text(object.id, placed, marked.0, marked.1) {
            Ok(new) => edits.push(Splice {
                range: object.ops.clone(),
                anchor: anchor(object.ops.start),
                new,
                keep: Some(index),
            }),
            Err(reason) => refused.push((object.id, reason)),
        }
    }
    let placed: BTreeSet<ContentObjectId> = removal
        .placed
        .keys()
        .filter(|id| !refused.iter().any(|(r, _)| r == *id))
        .copied()
        .collect();
    let edited: BTreeSet<ContentObjectId> = removal
        .objects
        .iter()
        .chain(removal.glyphs.keys())
        .chain(removal.placed.keys())
        .copied()
        .collect();
    for (index, new) in ir.spacing_kept(&placed, &edited) {
        if let Some(object) = ir.objects.get(index) {
            edits.push(Splice {
                range: object.ops.clone(),
                anchor: anchor(object.ops.start),
                new,
                keep: Some(index),
            });
        }
    }
}

#[cfg(not(laminapdf_unstable_redaction))]
const fn redaction_splices(
    _: &ContentOps,
    _: &Removal,
    _: (&BTreeSet<usize>, &BTreeMap<usize, ContentOp>),
    _: &mut Vec<Splice>,
    _: &mut Vec<(ContentObjectId, NotEditable)>,
) {
}

#[cfg(test)]
#[path = "remove_tests.rs"]
mod tests;
