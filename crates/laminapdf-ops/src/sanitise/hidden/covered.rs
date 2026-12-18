//! Covered text (a failed redaction's box painted over it) leaves the same fixed 2 em gap as an
//! applied redaction (E12 plan §3.2, #926): the rest of its line is laid out again through the
//! redaction relayout, and the cover makes way for the box drawn over each gap. Where the line
//! can't move safely, or the cover isn't a plain filled shape over nothing but the text that
//! goes, the text goes with the exact gap the rest of the strip leaves, and the page lists
//! [`KeptKind::CoveredTextWidth`].

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{Brush, ContentObjectKind, ContentOps, PaintColour};
use laminapdf_extract::{DropReason, HiddenGlyphs};
use laminapdf_model::{PageFrame, RectPt};

use super::super::report::KeptKind;
use super::super::walk::Budget;
use super::page::quad_box;
use super::{Place, Plan};
use crate::error::{Error, Result};
use crate::redaction::relay::{self, BoxLook, OverlayBox, PageRead, Places, V, Work};

/// How far a glyph's box may stick out of the cover that hides it, in page points: what
/// rounding in the content leaves.
const SLACK: f64 = 0.01;

/// A page as the strip read it.
#[derive(Clone, Copy)]
pub(super) struct Read<'a, 'p> {
    doc: &'a laminapdf_model::Document,
    page: &'a laminapdf_model::Page<'p>,
    ir: &'a ContentOps,
    hidden: &'a HiddenGlyphs,
    frame: &'a PageFrame,
}

impl<'a, 'p> Read<'a, 'p> {
    pub(super) const fn new(
        doc: &'a laminapdf_model::Document,
        page: &'a laminapdf_model::Page<'p>,
        ir: &'a ContentOps,
        hidden: &'a HiddenGlyphs,
        frame: &'a PageFrame,
    ) -> Self {
        Self {
            doc,
            page,
            ir,
            hidden,
            frame,
        }
    }
}

/// The covers the strip replaces, by object position, each with its colour, which fills the
/// boxes that replace it, and the cover of each glyph that goes.
struct Covers {
    colours: BTreeMap<usize, PaintColour>,
    of: BTreeMap<usize, usize>,
}

/// Plans the covered glyphs `plan` takes from the page's own text objects through the
/// relayout: the text objects on their lines written again with the fixed gap, the covers
/// deleted. Returns the boxes to draw over the gaps; none when nothing is covered or the plan
/// keeps the exact gap instead (listed).
///
/// # Errors
/// [`Error::SanitiseLimit`] when the budget runs out; the document's own errors.
pub(super) fn relay_covered(
    page: Read<'_, '_>,
    plan: &mut Plan,
    place: Place,
    budget: &Budget,
) -> Result<Vec<OverlayBox>> {
    let Read { ir, hidden, .. } = page;
    let places = Places::new(ir, &hidden.text);
    let taken = taken(ir, hidden, &places, plan);
    if taken.is_empty() {
        return Ok(Vec::new());
    }
    let Some((relaid, covers)) = relaid(page, &places, &taken, plan, budget)? else {
        let objects: BTreeSet<usize> = taken.iter().filter_map(|&g| places.of(g).object).collect();
        plan.keep(KeptKind::CoveredTextWidth, place.holder, place.index, objects.len());
        return Ok(Vec::new());
    };
    take(ir, plan, relaid.removal, &covers.colours);
    Ok(relaid.boxes)
}

/// The covered glyphs of the page's own text objects that the plan removes.
fn taken(ir: &ContentOps, hidden: &HiddenGlyphs, places: &Places, plan: &Plan) -> BTreeSet<usize> {
    (0..hidden.text.glyphs.len())
        .filter(|&g| hidden.reasons.get(g).copied().flatten() == Some(DropReason::Covered))
        .filter(|&g| {
            let at = places.of(g);
            let Some(id) = at
                .object
                .and_then(|k| ir.objects().get(k))
                .map(laminapdf_content::ContentObject::id)
            else {
                return false;
            };
            plan.removal.objects.contains(&id)
                || plan
                    .removal
                    .glyphs
                    .get(&id)
                    .and_then(|(_, gone)| gone.get(at.position))
                    .copied()
                    .unwrap_or(false)
        })
        .collect()
}

/// The page laid out again without `taken`, with the covers it replaces; `None` when it can't
/// be, safely.
fn relaid(
    page: Read<'_, '_>,
    places: &Places,
    taken: &BTreeSet<usize>,
    plan: &Plan,
    budget: &Budget,
) -> Result<Option<(relay::Relaid, Covers)>> {
    let Read {
        doc,
        page: model_page,
        ir,
        hidden,
        frame,
    } = page;
    let Some(covers) = covers(ir, hidden, places, taken, plan, frame, budget)? else {
        return Ok(None);
    };
    let skipped: BTreeSet<usize> = covers.colours.keys().copied().collect();
    let read = PageRead {
        ir,
        text: &hidden.text,
        frame,
        places,
        taken,
        skipped: &skipped,
    };
    let look = |g: usize| BoxLook {
        colour: covers.of.get(&g).and_then(|k| covers.colours.get(k)).copied(),
        ..BoxLook::default()
    };
    let Some(annotations) = annotation_rects(doc, model_page)? else {
        return Ok(None);
    };
    let lent = usize::try_from(budget.left()).unwrap_or(usize::MAX);
    let work = Work::limited(lent);
    let result = relay::relay(read, annotations, &look, &work, 0);
    budget.spend(lent - work.left())?;
    let relaid = match result {
        Ok(relaid) => relaid,
        Err(Error::RedactionIncomplete { .. }) => return Ok(None),
        Err(_) if work.left() == 0 => return Err(Error::SanitiseLimit),
        Err(e) => return Err(e),
    };
    Ok(keeps_what_shows(ir, hidden, places, taken, plan, &relaid.removal).then_some((relaid, covers)))
}

/// The covers of `taken`; `None` when a glyph has no cover the strip can replace.
fn covers(
    ir: &ContentOps,
    hidden: &HiddenGlyphs,
    places: &Places,
    taken: &BTreeSet<usize>,
    plan: &Plan,
    frame: &PageFrame,
    budget: &Budget,
) -> Result<Option<Covers>> {
    let mut candidates: BTreeMap<usize, (RectPt, PaintColour)> = BTreeMap::new();
    for (k, object) in ir.objects().iter().enumerate() {
        budget.charge()?;
        if object.kind() != ContentObjectKind::Path
            || plan.removal.objects.contains(&object.id())
            || ir.removal_refusal(object.id()).is_some()
        {
            continue;
        }
        let (Some(bounds), Ok(paint)) = (object.bounds(), ir.paint(object.id(), frame)) else {
            continue;
        };
        if let Brush::Colour(colour) = paint.fill {
            candidates.insert(k, (bounds, colour));
        }
    }
    let mut cover_of = BTreeMap::new();
    for &g in taken {
        budget.spend(candidates.len())?;
        let (Some(object), Some(glyph)) = (places.of(g).object, hidden.text.glyphs.get(g)) else {
            return Ok(None);
        };
        let quad = quad_box(&glyph.quad);
        // The last one drawn over it is what a reader sees.
        let cover = candidates
            .range(object + 1..)
            .rev()
            .find(|(_, (bounds, _))| contains(bounds, &quad, SLACK))
            .map(|(&k, _)| k);
        let Some(cover) = cover else { return Ok(None) };
        cover_of.insert(g, cover);
    }
    let used: BTreeSet<usize> = cover_of.values().copied().collect();
    for &k in &used {
        let Some((bounds, _)) = candidates.get(&k) else {
            return Ok(None);
        };
        budget.spend(hidden.text.glyphs.len() + ir.objects().len())?;
        if !hides_only(ir, hidden, taken, &used, k, bounds) {
            return Ok(None);
        }
    }
    let colours = candidates
        .into_iter()
        .filter(|(k, _)| used.contains(k))
        .map(|(k, (_, colour))| (k, colour))
        .collect();
    Ok(Some(Covers { colours, of: cover_of }))
}

/// Whether taking away cover `k` (box `bounds`) shows nothing that stays: every glyph a reader
/// would see under it goes (white space draws nothing), and the only other drawings it meets are
/// filled shapes drawn before it that hold it whole (a background), and the other covers.
fn hides_only(
    ir: &ContentOps,
    hidden: &HiddenGlyphs,
    taken: &BTreeSet<usize>,
    covers: &BTreeSet<usize>,
    k: usize,
    bounds: &RectPt,
) -> bool {
    let glyphs_go = hidden.text.glyphs.iter().enumerate().all(|(g, glyph)| {
        let [x, y] = middle(&glyph.quad);
        glyph.invisible || white(glyph) || taken.contains(&g) || !inside(bounds, x, y)
    });
    let others_stay_whole = ir.objects().iter().enumerate().all(|(j, other)| {
        if j == k || covers.contains(&j) || other.kind() == ContentObjectKind::Text {
            return true;
        }
        let Some(theirs) = other.bounds() else { return true };
        if !overlaps(&theirs, bounds) {
            return true;
        }
        j < k
            && other.kind() == ContentObjectKind::Path
            && contains(&theirs, bounds, 0.0)
            && ir.removal_refusal(other.id()).is_none()
    });
    glyphs_go && others_stay_whole
}

/// Whether what the relayout writes keeps every glyph a reader sees, where it was: each one it
/// takes out is covered or white space; the content can write every object it rewrites (were
/// one refused, the cover would go and the text stay); no object it rewrites loses glyphs for
/// another reason too (the exact-gap removal of tiny or low-contrast text, which the rewrite
/// would undo); and no object after the first it rewrites loses glyphs that way while inheriting
/// character or word spacing, which the rewrite sets to 0 and the exact gaps were measured with.
fn keeps_what_shows(
    ir: &ContentOps,
    hidden: &HiddenGlyphs,
    places: &Places,
    taken: &BTreeSet<usize>,
    plan: &Plan,
    removal: &laminapdf_content::Removal,
) -> bool {
    let position: BTreeMap<_, usize> = ir.objects().iter().enumerate().map(|(k, o)| (o.id(), k)).collect();
    let first = removal.placed.keys().filter_map(|id| position.get(id)).min().copied();
    let spacing_kept = plan
        .removal
        .glyphs
        .keys()
        .filter(|id| !removal.placed.contains_key(id))
        .filter(|id| first.is_some_and(|f| position.get(id).is_some_and(|&p| p > f)))
        .filter_map(|id| ir.object(*id).and_then(laminapdf_content::ContentObject::state))
        .all(|s| s.text.char_spacing == 0.0 && s.text.word_spacing == 0.0);
    spacing_kept
        && removal.placed.iter().all(|(id, placed)| {
            if plan.removal.objects.contains(id) {
                return true;
            }
            let Some(&k) = position.get(id) else { return false };
            let members = places.members(k);
            let dropped_ok = members.iter().enumerate().all(|(i, &g)| {
                let kept = placed.targets.get(i).is_some_and(Option::is_some);
                kept || taken.contains(&g) || hidden.text.glyphs.get(g).is_some_and(white)
            });
            let only_covered = plan
                .removal
                .glyphs
                .get(id)
                .is_none_or(|(_, gone)| members.iter().zip(gone).all(|(g, &goes)| goes == taken.contains(g)));
            dropped_ok && only_covered && ir.placed_refusal(*id, placed).is_none()
        })
}

/// Whether a glyph is white space, which draws nothing; a glyph without text (a font with no
/// Unicode mapping) may draw anything.
fn white(glyph: &laminapdf_text::Glyph) -> bool {
    !glyph.text.is_empty() && glyph.text.trim().is_empty()
}

/// The rectangles of the page's annotations but Popups, as four corners in user space, which
/// the text after a removed stretch can't move out from under. Unapplied redaction marks count:
/// the strip keeps them, and applying one later must find the text it was drawn over. Read
/// without the duplicate-name check, which the strip has no use for. `None` for an annotation
/// given as a direct dictionary or a `/Rect` that can't be read, which can't be placed.
fn annotation_rects(doc: &laminapdf_model::Document, page: &laminapdf_model::Page<'_>) -> Result<Option<Vec<[V; 4]>>> {
    let mut out = Vec::new();
    for link in doc.annotation_links(page)? {
        if link.subtype == laminapdf_model::AnnotSubtype::Popup {
            continue;
        }
        let Some(object) = link.id.as_lamina_id().obj_ref() else {
            return Ok(None);
        };
        let Some(rect) = crate::annot::object_dict(doc, object)?.and_then(|d| d.get("Rect").cloned()) else {
            continue;
        };
        let Some(r) = crate::annot::geom::rect_of(&rect) else {
            return Ok(None);
        };
        out.push([[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]]);
    }
    Ok(Some(out))
}

/// Moves the relayout's rewrite into the plan: each text object it writes again leaves the
/// exact-gap removal (one the plan deletes whole stays deleted), the replacement text around a
/// removed glyph goes, and the covers are deleted.
fn take(ir: &ContentOps, plan: &mut Plan, removal: laminapdf_content::Removal, covers: &BTreeMap<usize, PaintColour>) {
    for (id, placed) in removal.placed {
        if plan.removal.objects.contains(&id) {
            continue;
        }
        plan.removal.glyphs.remove(&id);
        plan.removal.placed.insert(id, placed);
    }
    let sequences = &plan.removal.sequences;
    let cleared: Vec<usize> = removal.cleared.into_iter().filter(|s| !sequences.contains(s)).collect();
    plan.removal.cleared.extend(cleared);
    for object in covers.keys().filter_map(|&k| ir.objects().get(k)) {
        plan.removal.objects.insert(object.id());
        plan.dropped.extend(ir.object_resource_names(object.id()));
    }
}

/// The middle of a glyph's quad.
fn middle(quad: &laminapdf_text::Quad) -> [f64; 2] {
    let (x, y) = quad
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.x.get() / 4.0, y + p.y.get() / 4.0));
    [x, y]
}

/// Whether `outer` holds `inner`, give or take `slack`.
fn contains(outer: &RectPt, inner: &RectPt, slack: f64) -> bool {
    outer.x0.get() - slack <= inner.x0.get()
        && outer.y0.get() - slack <= inner.y0.get()
        && inner.x1.get() <= outer.x1.get() + slack
        && inner.y1.get() <= outer.y1.get() + slack
}

/// Whether the point lies inside `rect`.
fn inside(rect: &RectPt, x: f64, y: f64) -> bool {
    rect.x0.get() < x && x < rect.x1.get() && rect.y0.get() < y && y < rect.y1.get()
}

/// Whether two rectangles share more than an edge.
fn overlaps(a: &RectPt, b: &RectPt) -> bool {
    a.x0.get() < b.x1.get() && b.x0.get() < a.x1.get() && a.y0.get() < b.y1.get() && b.y0.get() < a.y1.get()
}
