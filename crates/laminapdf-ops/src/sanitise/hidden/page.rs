//! Planning a page's removals: its objects and glyphs judged against its layers, the page's
//! edges and `laminapdf-extract`'s flags; the operators outside every object an off layer
//! holds; and the marked-content sequences left with nothing that draws.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObject, ContentObjectId, ContentObjectKind, ContentOps, ContentOwner, ShownGlyph, Tee};
use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_extract::{DropReason, ExtractError, HiddenGlyphs};
use laminapdf_model::{PageFrame, Pt, RectPt, Visibility};
use laminapdf_syntax::CancelToken;
use laminapdf_text::TextExtractor;

use super::super::report::{KeptKind, Removed, RemovedKind};
use super::super::walk::Budget;
use super::{Layers, Place, Plan, delete, kind_name, marked_states, within, xobject_state};
use crate::error::Result;

/// Counts the operators the interpreter runs, nested forms included, for the budget.
#[derive(Default)]
struct Meter(usize);

impl laminapdf_content::Visitor for Meter {
    fn operator(&mut self, _: &laminapdf_content::Op<'_>, _: usize) {
        self.0 = self.0.saturating_add(1);
    }
}

/// The operators that only set state, which an off layer's content keeps (ISO 32000-2
/// §8.11.3.2: what is hidden isn't drawn, but the state still changes).
const STATE: [&[u8]; 33] = [
    b"q", b"Q", b"cm", b"w", b"J", b"j", b"M", b"d", b"ri", b"i", b"gs", b"CS", b"cs", b"SC", b"SCN", b"sc", b"scn",
    b"G", b"g", b"RG", b"rg", b"K", b"k", b"Tc", b"Tw", b"Tz", b"TL", b"Tf", b"Tr", b"Ts", b"BX", b"EX", b"d0",
];

/// Whether the keyword opens or closes a marked-content sequence.
fn brackets(keyword: &[u8]) -> bool {
    matches!(keyword, b"BMC" | b"BDC" | b"EMC")
}

/// Whether the keyword draws when it runs outside every object.
fn draws(keyword: &[u8]) -> bool {
    matches!(
        keyword,
        b"Tj" | b"TJ" | b"'" | b"\"" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*"
    )
}

/// The reason a glyph goes, as the report's `subtype`; `None` for one that stays.
pub(super) const fn text_reason(reason: Option<DropReason>) -> Option<&'static str> {
    match reason {
        Some(DropReason::OffPage) => Some("off-page"),
        Some(DropReason::Tiny) => Some("tiny"),
        Some(DropReason::LowContrast) => Some("low-contrast"),
        Some(DropReason::Covered) => Some("covered"),
        _ => None,
    }
}

/// The larger of the two scales a matrix applies.
fn max_scale(m: &laminapdf_model::Matrix) -> f64 {
    m.a.hypot(m.b).max(m.c.hypot(m.d))
}

/// `rect` grown by `margin` on every side.
fn grown(rect: &RectPt, margin: f64) -> RectPt {
    RectPt::new(
        Pt::new(rect.x0.get() - margin),
        Pt::new(rect.y0.get() - margin),
        Pt::new(rect.x1.get() + margin),
        Pt::new(rect.y1.get() + margin),
    )
}

/// How far, in page units, an object's ink may reach past the box the recorder gave it: a
/// stroke's half width at the larger axis scale, times the miter limit or the corner a cap
/// makes; a text object's whole em, since the recorder places glyphs by a typical ascent; a
/// form's own size, since what it draws inside is boxed the same way. `None` when it can't be
/// told (no recorded state), and the object counts as on the page.
fn reach(object: &ContentObject, em: f64, unit: f64) -> Option<f64> {
    let state = object.state()?;
    Some(
        unit * match object.kind() {
            ContentObjectKind::Path => {
                state.line_width.abs() / 2.0 * max_scale(&state.ctm) * state.miter_limit.max(std::f64::consts::SQRT_2)
            }
            ContentObjectKind::Text => em.max(state.text.font_size.abs() * max_scale(&state.ctm)),
            ContentObjectKind::Image | ContentObjectKind::Shading => 0.0,
            _ => object
                .bounds()
                .map_or(0.0, |b| b.width().get().max(b.height().get()) / unit),
        },
    )
}

/// Whether the object lies wholly outside the page with its ink's reach, and whether it lies
/// outside by its box alone but the reach could bring it on (kept and listed).
fn off_page(object: &ContentObject, em: f64, frame: &PageFrame) -> (bool, bool) {
    let (width, height) = (frame.width(), frame.height());
    let Some(bounds) = object.bounds() else {
        return (false, false);
    };
    if !bounds.outside_page(width, height) {
        return (false, false);
    }
    match reach(object, em, frame.user_unit()) {
        Some(margin) if grown(&bounds, margin).outside_page(width, height) => (true, false),
        _ => (false, true),
    }
}

/// The page's text tied to the content: each glyph's operator (the show, or the `Do` of the
/// form that shows it) and whether a form shows it, and each text object's glyphs.
struct Text<'h> {
    hidden: &'h HiddenGlyphs,
    /// Each glyph's operator and whether a form shows it.
    places: Vec<Option<(usize, bool)>>,
    /// Each text object's glyphs, with the operator that shows each.
    objects: BTreeMap<ContentObjectId, Vec<(usize, usize)>>,
}

impl<'h> Text<'h> {
    fn new(ir: &ContentOps, hidden: &'h HiddenGlyphs, owner: &[Option<usize>]) -> Self {
        let shows = ir.show_places();
        let mut objects: BTreeMap<ContentObjectId, Vec<(usize, usize)>> = BTreeMap::new();
        let mut places = Vec::with_capacity(hidden.text.glyphs.len());
        for (index, glyph) in hidden.text.glyphs.iter().enumerate() {
            let place = usize::try_from(glyph.show)
                .ok()
                .and_then(|s| shows.get(s))
                .and_then(|p| p.operator.map(|op| (op, p.in_form)));
            if let Some((op, false)) = place
                && let Some(object) = owner.get(op).copied().flatten().and_then(|o| ir.objects().get(o))
                && object.kind() == ContentObjectKind::Text
            {
                objects.entry(object.id()).or_default().push((index, op));
            }
            places.push(place);
        }
        Self {
            hidden,
            places,
            objects,
        }
    }
}

/// The glyphs of a text object as [`ContentOps::remove_content`] takes them, from each glyph's
/// font; `None` when a font is direct or can't be read, or the text is vertical.
fn shown(
    doc: &laminapdf_model::Document,
    text: &Text<'_>,
    glyphs: &[(usize, usize)],
    extractor: &mut TextExtractor,
    encoders: &mut BTreeMap<ObjRef, Option<laminapdf_text::FontEncoder>>,
) -> Result<Option<Vec<ShownGlyph>>> {
    let page = &text.hidden.text.glyphs;
    let mut out = Vec::with_capacity(glyphs.len());
    for &(g, _) in glyphs {
        let Some(glyph) = page.get(g) else { return Ok(None) };
        let Some(font) = glyph.font else { return Ok(None) };
        if glyph.vertical {
            return Ok(None);
        }
        let encoder = match encoders.entry(font) {
            std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let used: Vec<_> = page.iter().filter(|x| x.font == Some(font)).map(|x| x.code).collect();
                slot.insert(match extractor.font_encoder(doc, font, &used) {
                    Ok(encoder) => Some(encoder),
                    Err(e) if e.must_propagate() => return Err(e.into()),
                    Err(_) => None,
                })
            }
        };
        let Some(encoder) = encoder else {
            return Ok(None);
        };
        out.push(crate::content::shown_glyph(encoder.glyph(glyph.code)));
    }
    Ok(Some(out))
}

/// What judging one text object's glyphs found.
struct Judged {
    gone: Vec<bool>,
    reasons: BTreeSet<(RemovedKind, &'static str)>,
    /// A glyph that stays is in a layer that can't be decided.
    unsure: bool,
    /// Glyphs flagged off the page whose ink may reach onto it.
    near_edge: bool,
}

/// A text object's glyphs judged one by one: what its layer hides, what lies wholly off the page
/// (`off_page`, the object's box with its reach), and what reveal's low-contrast, tiny and
/// covered flags hide (a glyph flagged off the page only when its box grown by its size still
/// is); never invisible text by its own flag.
fn judge_text(
    op_states: &[Visibility],
    hidden: &HiddenGlyphs,
    glyphs: &[(usize, usize)],
    off_page: bool,
    frame: &PageFrame,
) -> Judged {
    let mut judged = Judged {
        gone: Vec::with_capacity(glyphs.len()),
        reasons: BTreeSet::new(),
        unsure: false,
        near_edge: false,
    };
    for &(g, op) in glyphs {
        let layer = op_states.get(op).copied().unwrap_or(Visibility::Visible);
        let mut flag = text_reason(hidden.reasons.get(g).copied().flatten());
        if flag == Some("off-page")
            && let Some(glyph) = hidden.text.glyphs.get(g)
        {
            let quad = quad_box(&glyph.quad);
            if !grown(&quad, glyph.size * frame.user_unit()).outside_page(frame.width(), frame.height()) {
                judged.near_edge = true;
                flag = None;
            }
        }
        let goes = if layer == Visibility::Hidden {
            judged.reasons.insert((RemovedKind::LayerContent, "text"));
            true
        } else if off_page {
            judged.reasons.insert((RemovedKind::OffPageContent, "text"));
            true
        } else if let Some(flag) = flag {
            judged.reasons.insert((RemovedKind::HiddenText, flag));
            true
        } else {
            judged.unsure |= layer == Visibility::Unknown;
            false
        };
        judged.gone.push(goes);
    }
    judged
}

/// The smallest rectangle around a glyph's quad.
fn quad_box(quad: &laminapdf_text::Quad) -> RectPt {
    let xs = quad.iter().map(|p| p.x.get());
    let ys = quad.iter().map(|p| p.y.get());
    RectPt::new(
        Pt::new(xs.clone().fold(f64::INFINITY, f64::min)),
        Pt::new(ys.clone().fold(f64::INFINITY, f64::min)),
        Pt::new(xs.fold(f64::NEG_INFINITY, f64::max)),
        Pt::new(ys.fold(f64::NEG_INFINITY, f64::max)),
    )
}

/// Whether a text object is drawn under a blend mode other than `Normal` or a soft mask, where
/// the colour of its glyphs on the page can't be told, so whether it is low contrast can't be
/// either.
fn blended(object: &ContentObject) -> bool {
    object
        .state()
        .is_some_and(|s| s.blend_mode != laminapdf_model::BlendMode::Normal || s.soft_mask)
}

/// Reads the page and its text in one walk, charging the interpreter's work to `budget`.
fn read(
    doc: &laminapdf_model::Document,
    page: &laminapdf_model::Page<'_>,
    budget: &Budget,
) -> Result<Option<(ContentOps, HiddenGlyphs)>> {
    let Some(mut ir) = tolerant(ContentOps::read_page(
        doc,
        page.cos(),
        ContentOwner::Page(page.id().clone()),
    ))?
    else {
        return Ok(None);
    };
    let mut meter = Meter::default();
    let hidden = {
        let mut recorder = ir.recorder(page.frame()?);
        match laminapdf_extract::hidden_glyphs(doc, page, &mut Tee(&mut recorder, &mut meter), &CancelToken::new()) {
            Ok(hidden) => hidden,
            Err(ExtractError::Document(e)) if e.must_propagate() => return Err(e.into()),
            Err(_) => return Ok(None),
        }
    };
    // The interpreter can't be stopped mid-walk, but its limits bound one page's work; the
    // page's operators and glyphs are charged once it ends.
    budget.spend(meter.0.saturating_add(hidden.text.glyphs.len()))?;
    Ok(Some((ir, hidden)))
}

/// Plans page `index`'s removals; with its IR (recorded) for the writer. `None` when the page's
/// content can't be read, which the plan keeps.
pub(super) fn plan_page(
    doc: &laminapdf_model::Document,
    index: usize,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Plan, Option<ContentOps>)> {
    let mut plan = Plan::default();
    let pages = doc.pages()?;
    let Some(page) = pages.get(index) else {
        return Ok((plan, None));
    };
    let place = Place {
        holder: page.cos().obj_ref.map(|r| r.num),
        index: u32::try_from(index).ok(),
    };
    let frame = page.frame()?;
    let Some((ir, hidden)) = read(doc, &page, budget)? else {
        plan.keep(KeptKind::UnreadableContent, place.holder, place.index, 1);
        return Ok((plan, None));
    };
    let resources = page.resources();
    let (op_states, seq_states) = marked_states(doc, &ir, resources, layers, budget)?;
    let owner = owners(&ir);
    let text = Text::new(&ir, &hidden, &owner);
    let mut extractor = TextExtractor::new();
    let mut encoders = BTreeMap::new();
    let mut tally = Tally::default();
    // Objects that stay, whose marked content must stay around them.
    let mut staying: Vec<ContentObjectId> = Vec::new();
    for object in ir.objects() {
        budget.charge()?;
        let (id, kind, range) = (object.id(), object.kind(), object.operators());
        let glyphs = text.objects.get(&id).map(Vec::as_slice).unwrap_or_default();
        let em = glyphs
            .iter()
            .filter_map(|&(g, _)| hidden.text.glyphs.get(g))
            .map(|g| g.size)
            .fold(0.0, f64::max);
        let (off, near) = off_page(object, em, &frame);
        tally.near_edge += usize::from(near);
        let last = range.end.checked_sub(1).and_then(|i| op_states.get(i)).copied();
        let mut state = last.unwrap_or(Visibility::Visible);
        let mut xobject = None;
        if matches!(
            kind,
            ContentObjectKind::Form | ContentObjectKind::Image | ContentObjectKind::XObject
        ) {
            let (own, number) = xobject_state(doc, &ir, &range, resources, layers, budget)?;
            state = within(state, own);
            xobject = number;
        }
        if kind != ContentObjectKind::Text || glyphs.is_empty() {
            let reason = match state {
                Visibility::Hidden => Some(RemovedKind::LayerContent),
                _ if off => Some(RemovedKind::OffPageContent),
                Visibility::Unknown => {
                    tally.undecided += 1;
                    None
                }
                _ => None,
            };
            match reason {
                Some(r) => delete(
                    &mut plan,
                    &ir,
                    id,
                    vec![place.item(r, xobject, kind_name(kind))],
                    place,
                    &mut staying,
                ),
                None => staying.push(id),
            }
            continue;
        }
        let judged = judge_text(&op_states, &hidden, glyphs, off, &frame);
        tally.undecided += usize::from(judged.unsure);
        tally.near_edge += usize::from(judged.near_edge);
        let items: Vec<Removed> = judged.reasons.iter().map(|&(r, s)| place.item(r, None, s)).collect();
        let gone = judged.gone;
        if gone.iter().all(|g| *g) {
            delete(&mut plan, &ir, id, items, place, &mut staying);
        } else if gone.iter().any(|g| *g) {
            match shown(doc, &text, glyphs, &mut extractor, &mut encoders)? {
                Some(shown) if ir.glyph_refusal(id, &shown, &gone).is_none() => {
                    plan.removal.glyphs.insert(id, (shown, gone));
                    plan.items.insert(id, items);
                }
                _ => {
                    plan.keep(KeptKind::NotRemovable, place.holder, place.index, 1);
                    staying.push(id);
                }
            }
        } else {
            tally.blended += usize::from(blended(object));
            staying.push(id);
        }
    }
    strays(&mut plan, &ir, &op_states, &owner);
    sweep(&mut plan, &ir, &seq_states, &staying, &owner, &text.objects, place);
    tally.kept_text(&plan, &ir, &text, &owner);
    tally.list(&mut plan, place);
    Ok((plan, Some(ir)))
}

/// For each operator, the index of the object that holds it in [`ContentOps::objects`].
pub(super) fn owners(ir: &ContentOps) -> Vec<Option<usize>> {
    let mut out = vec![None; ir.operators().len()];
    for (index, object) in ir.objects().iter().enumerate() {
        for slot in out.get_mut(object.operators()).unwrap_or_default() {
            *slot = Some(index);
        }
    }
    out
}

/// Plans the removal of what an off layer holds outside every object: a text show outside a
/// text object, a marked point with its property list, a painting operator whose path an
/// earlier object began. The state operators stay, as the layer's own state changes do.
pub(super) fn strays(plan: &mut Plan, ir: &ContentOps, op_states: &[Visibility], owner: &[Option<usize>]) {
    for (i, op) in ir.operators().iter().enumerate() {
        let keyword = op.operator().keyword();
        if op_states.get(i) == Some(&Visibility::Hidden)
            && owner.get(i).copied().flatten().is_none()
            && !brackets(keyword)
            && !STATE.contains(&keyword)
        {
            plan.removal.operators.insert(i);
        }
    }
}

/// Decides which marked-content sequences go, and which MCIDs lose content. A sequence goes
/// when everything it holds that draws goes (and it holds something): its property list could
/// carry the removed text (`/ActualText`, `/Alt`, `/E`), and an off layer's group with it. One
/// that holds an object that stays, or a stray that draws and stays, stays. An inline property
/// list with replacement text that goes is listed.
pub(super) fn sweep(
    plan: &mut Plan,
    ir: &ContentOps,
    states: &[Visibility],
    staying: &[ContentObjectId],
    owner: &[Option<usize>],
    text_objects: &BTreeMap<ContentObjectId, Vec<(usize, usize)>>,
    place: Place,
) {
    // Per operator: does it draw something that stays, or something that goes?
    let mut shows_kept: BTreeSet<usize> = BTreeSet::new();
    let mut shows_gone: BTreeSet<usize> = BTreeSet::new();
    for (id, (_, gone)) in &plan.removal.glyphs {
        for (&(_, op), &goes) in text_objects
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .zip(gone)
        {
            if goes {
                shows_gone.insert(op);
            } else {
                shows_kept.insert(op);
            }
        }
    }
    let count = ir.operators().len();
    let (mut stays, mut goes) = (vec![0_u32; count + 1], vec![0_u32; count + 1]);
    for (i, op) in ir.operators().iter().enumerate() {
        let object = owner.get(i).copied().flatten().and_then(|o| ir.objects().get(o));
        let last = object.is_some_and(|o| o.operators().end == i + 1);
        let (s, g) = match object {
            Some(o) if plan.removal.objects.contains(&o.id()) => (false, last),
            Some(o) if plan.removal.glyphs.contains_key(&o.id()) => (shows_kept.contains(&i), shows_gone.contains(&i)),
            Some(_) => (last, false),
            None if plan.removal.operators.contains(&i) => (false, true),
            None => (draws(op.operator().keyword()), false),
        };
        let (before_s, before_g) = (stays.get(i).copied().unwrap_or(0), goes.get(i).copied().unwrap_or(0));
        if let Some(slot) = stays.get_mut(i + 1) {
            *slot = before_s + u32::from(s);
        }
        if let Some(slot) = goes.get_mut(i + 1) {
            *slot = before_g + u32::from(g);
        }
    }
    let blocked: BTreeSet<usize> = staying
        .iter()
        .filter_map(|id| ir.object(*id))
        .flat_map(|o| o.marked().iter().copied())
        .collect();
    let between =
        |prefix: &[u32], a: usize, b: usize| prefix.get(b).copied().unwrap_or(0) - prefix.get(a).copied().unwrap_or(0);
    for (index, seq) in ir.marked().iter().enumerate() {
        let Some(end) = seq.end else { continue };
        let hidden = states.get(index) == Some(&Visibility::Hidden);
        let (s, g) = (between(&stays, seq.begin, end + 1), between(&goes, seq.begin, end + 1));
        let emptied = g > 0 && s == 0;
        if (hidden && !blocked.contains(&index)) || (emptied && !blocked.contains(&index)) {
            plan.removal.sequences.insert(index);
            let begin = ir.operators().get(seq.begin);
            match begin.map(laminapdf_content::ContentOp::operands) {
                Some([_, Object::Name(name), ..]) => {
                    plan.dropped
                        .insert(laminapdf_content::ResourceName::new("Properties", name.clone()));
                }
                Some([_, Object::Dict(list), ..]) if replacement_text(list) => {
                    plan.alternate
                        .push(place.item(RemovedKind::AlternateText, None, "marked-content"));
                }
                _ => {}
            }
        }
        if g > 0
            && let Some(mcid) = seq.mcid
        {
            plan.touched_mcids.insert(mcid);
        }
    }
}

/// Whether a property list or structure element holds replacement text that could carry the
/// content it stands for.
pub(super) fn replacement_text(dict: &Dict) -> bool {
    ["ActualText", "Alt", "E"].iter().any(|k| dict.contains_key(k))
}

/// What a page's plan keeps beyond single objects, counted as it goes.
#[derive(Default)]
struct Tally {
    undecided: usize,
    near_edge: usize,
    blended: usize,
    invisible: usize,
    clipped: usize,
    in_forms: usize,
    under_annotations: usize,
    strays: usize,
}

impl Tally {
    /// Counts the page's hidden text that stays: invisible and clipped runs, and glyphs an
    /// annotation covers, a form shows, or a show outside every text object draws, unless the
    /// plan takes them (an off layer, an object off the page, a form's `Do`).
    fn kept_text(&mut self, plan: &Plan, ir: &ContentOps, text: &Text<'_>, owner: &[Option<usize>]) {
        let goes = |g: usize| -> bool {
            let Some(Some((op, _))) = text.places.get(g).copied() else {
                return false;
            };
            if plan.removal.operators.contains(&op) {
                return true;
            }
            let Some(object) = owner.get(op).copied().flatten().and_then(|o| ir.objects().get(o)) else {
                return false;
            };
            if plan.removal.objects.contains(&object.id()) {
                return true;
            }
            let (Some(glyphs), Some((_, gone))) =
                (text.objects.get(&object.id()), plan.removal.glyphs.get(&object.id()))
            else {
                return false;
            };
            glyphs.iter().zip(gone).any(|(&(x, _), &goes)| x == g && goes)
        };
        let hidden = text.hidden;
        for run in &hidden.text.runs {
            let stays = run.glyphs.clone().any(|g| !goes(g));
            match hidden.reasons.get(run.glyphs.start).copied().flatten() {
                Some(DropReason::Invisible) if stays => self.invisible += 1,
                Some(DropReason::Clipped) if stays => self.clipped += 1,
                _ => {}
            }
        }
        for (g, place) in text.places.iter().enumerate() {
            if goes(g) {
                continue;
            }
            let reason = text_reason(hidden.reasons.get(g).copied().flatten()).is_some();
            let in_object = place.is_some_and(|(op, _)| owner.get(op).copied().flatten().is_some());
            match place {
                Some((_, true)) if reason => self.in_forms += 1,
                Some((_, false)) if reason && !in_object => self.strays += 1,
                _ => {}
            }
            if hidden.under_annotations.get(g).copied().unwrap_or(false) {
                self.under_annotations += 1;
            }
        }
    }

    fn list(&self, plan: &mut Plan, place: Place) {
        for (kind, count) in [
            (KeptKind::InvisibleText, self.invisible),
            (KeptKind::ClippedText, self.clipped),
            (KeptKind::HiddenTextInForm, self.in_forms),
            (KeptKind::CoveredByAnnotation, self.under_annotations),
            (KeptKind::UndecidedLayer, self.undecided),
            (KeptKind::NearPageEdge, self.near_edge),
            (KeptKind::BlendedText, self.blended),
            (KeptKind::NotRemovable, self.strays),
        ] {
            plan.keep(kind, place.holder, place.index, count);
        }
    }
}
