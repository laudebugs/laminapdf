//! Planning a page's removals: its objects and glyphs judged against its layers, the page's
//! edges and `laminapdf-extract`'s flags; the operators outside every object an off layer
//! holds; and the marked-content sequences left with nothing that draws.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObject, ContentObjectId, ContentObjectKind, ContentOps, ContentOwner, ShownGlyph, Tee};
use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_extract::{DropReason, ExtractError, HiddenGlyphs};
use laminapdf_model::{PageFrame, Pt, RectPt, Visibility};
use laminapdf_syntax::CancelToken;
use laminapdf_text::{Code, TextExtractor};

use super::super::report::{KeptKind, Removed, RemovedKind};
use super::super::walk::Budget;
use super::alternates::replacement_text;
use super::{Layers, Place, Plan, delete, kind_name, marked_states, within, xobject_state};
use crate::error::Result;
use crate::redaction::relay::OverlayBox;

/// Counts the operators the interpreter runs, nested forms included, for the budget.
#[derive(Default)]
struct Meter(usize);

impl laminapdf_content::Visitor for Meter {
    fn operator(&mut self, _: &laminapdf_content::Op<'_>, _: usize) {
        self.0 = self.0.saturating_add(1);
    }
}

/// The operators that only set state, which an off layer's content keeps (ISO 32000-2
/// §8.11.3.2: what is hidden isn't drawn, but the state still changes), and the ones that end a
/// path without painting it or make it the clip (`n`, `W`, `W*`): taking one out would let the
/// path join the next one, or lift the clip.
const STATE: [&[u8]; 37] = [
    b"q", b"Q", b"cm", b"w", b"J", b"j", b"M", b"d", b"ri", b"i", b"gs", b"CS", b"cs", b"SC", b"SCN", b"sc", b"scn",
    b"G", b"g", b"RG", b"rg", b"K", b"k", b"Tc", b"Tw", b"Tz", b"TL", b"Tf", b"Tr", b"Ts", b"BX", b"EX", b"d0", b"d1",
    b"n", b"W", b"W*",
];

/// Whether a path object stops before its painting operator: its last operator builds the path
/// or makes it the clip, and the operator that paints it (or ends it) comes later, outside the
/// object, which decides whether it shows.
fn unfinished(ir: &ContentOps, object: &ContentObject) -> bool {
    object.kind() == ContentObjectKind::Path
        && object
            .operators()
            .end
            .checked_sub(1)
            .and_then(|i| ir.operators().get(i))
            .is_some_and(|op| {
                matches!(
                    op.operator().keyword(),
                    b"m" | b"l" | b"c" | b"v" | b"y" | b"h" | b"re" | b"W" | b"W*"
                )
            })
}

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
/// makes; for text, `text_ink` (its em and its stroke, `None` for a font whose glyphs can draw
/// anywhere); a form's own size, since what it draws inside is boxed the same way. `None` when it
/// can't be told, and the object counts as on the page.
fn reach(object: &ContentObject, text_ink: Option<f64>, unit: f64) -> Option<f64> {
    let state = object.state()?;
    Some(
        unit * match object.kind() {
            ContentObjectKind::Path => {
                state.line_width.abs() / 2.0 * max_scale(&state.ctm) * state.miter_limit.max(std::f64::consts::SQRT_2)
            }
            ContentObjectKind::Text => text_ink?,
            ContentObjectKind::Image | ContentObjectKind::Shading => 0.0,
            _ => object
                .bounds()
                .map_or(0.0, |b| b.width().get().max(b.height().get()) / unit),
        },
    )
}

/// Whether the object lies wholly outside the page with its ink's reach, and whether it lies
/// outside by its box alone but the reach could bring it on (kept and listed).
fn off_page(object: &ContentObject, text_ink: Option<f64>, frame: &PageFrame) -> (bool, bool) {
    let (width, height) = (frame.width(), frame.height());
    let Some(bounds) = object.bounds() else {
        return (false, false);
    };
    if !bounds.outside_page(width, height) {
        return (false, false);
    }
    match reach(object, text_ink, frame.user_unit()) {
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
    /// Every glyph of the page, as it was read.
    read: Vec<Read>,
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
            read: hidden.text.glyphs.iter().map(as_read).collect(),
        }
    }

    /// The glyphs of the object that shows `glyphs`, as the page read them.
    fn own(&self, glyphs: &[(usize, usize)]) -> Option<Vec<Read>> {
        glyphs.iter().map(|&(g, _)| self.read.get(g).copied()).collect()
    }
}

/// A glyph as it was read: its font and code, and whether it is written vertically.
pub(super) type Read = (Option<ObjRef>, Code, bool);

/// The fonts' encoders, each read once.
#[derive(Default)]
pub(super) struct Encoders {
    extractor: TextExtractor,
    known: BTreeMap<ObjRef, Option<laminapdf_text::FontEncoder>>,
}

impl Encoders {
    /// The glyphs of a text object as [`ContentOps::remove_content`] takes them, from each
    /// glyph's font; `None` when a font is direct or can't be read, or the text is vertical.
    /// `used` lists the codes a font's encoder is read with.
    pub(super) fn encoded(
        &mut self,
        doc: &laminapdf_model::Document,
        glyphs: &[Read],
        used: &[Read],
    ) -> Result<Option<Vec<ShownGlyph>>> {
        let mut out = Vec::with_capacity(glyphs.len());
        for &(font, code, vertical) in glyphs {
            let Some(font) = font else { return Ok(None) };
            if vertical {
                return Ok(None);
            }
            let encoder = match self.known.entry(font) {
                std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    let used: Vec<_> = used.iter().filter(|x| x.0 == Some(font)).map(|x| x.1).collect();
                    slot.insert(match self.extractor.font_encoder(doc, font, &used) {
                        Ok(encoder) => Some(encoder),
                        Err(e) if e.must_propagate() => return Err(e.into()),
                        Err(_) => None,
                    })
                }
            };
            let Some(encoder) = encoder else {
                return Ok(None);
            };
            out.push(crate::content::shown_glyph(encoder.glyph(code)));
        }
        Ok(Some(out))
    }
}

/// How a page's glyph was read.
pub(super) fn as_read(glyph: &laminapdf_text::Glyph) -> Read {
    (glyph.font, glyph.code, glyph.vertical)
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
    (off_page, text_ink): (bool, Option<f64>),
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
            let outside = text_ink.is_some_and(|ink| {
                grown(&quad, ink.max(glyph.size) * frame.user_unit()).outside_page(frame.width(), frame.height())
            });
            if !outside {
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

/// How far a text object's ink may reach past its glyphs' boxes, in user space: an em, and half
/// the widest line width it strokes with (render modes 1, 2, 5, 6) at the larger axis scale.
/// `None` when a glyph is in a Type 3 font, whose glyph procedures can draw anywhere.
fn text_ink(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    object: &ContentObject,
    glyphs: &[(usize, usize)],
    hidden: &HiddenGlyphs,
    fonts: &mut BTreeMap<ObjRef, bool>,
    resources: Option<&Dict>,
) -> Result<Option<f64>> {
    if object.kind() != ContentObjectKind::Text {
        return Ok(Some(0.0));
    }
    let mut em = 0.0_f64;
    let mut direct_checked = false;
    for glyph in glyphs.iter().filter_map(|&(g, _)| hidden.text.glyphs.get(g)) {
        em = em.max(glyph.size);
        let Some(font) = glyph.font else {
            // A font given as a direct dictionary: read through the names the object sets it by.
            if !direct_checked {
                if !direct_fonts_plain(doc, ir, object, resources)? {
                    return Ok(None);
                }
                direct_checked = true;
            }
            continue;
        };
        let type3 = if let Some(known) = fonts.get(&font) {
            *known
        } else {
            let dict = tolerant(doc.object(font.num))?.and_then(|o| super::walk::dict_of(&o).cloned());
            let known = if let Some(d) = dict {
                super::walk::name(doc, &d, "Subtype")?.as_deref() == Some(b"Type3")
            } else {
                false
            };
            fonts.insert(font, known);
            known
        };
        if type3 {
            return Ok(None);
        }
    }
    let Some(state) = object.state() else {
        return Ok(None);
    };
    let ops = ir.operators().get(object.operators()).unwrap_or_default();
    let number = |op: &laminapdf_content::ContentOp| op.operands().first().and_then(Object::as_f64);
    let stroking = |mode: f64| [1.0, 2.0, 5.0, 6.0].contains(&mode);
    let strokes = matches!(state.text.render_mode, 1 | 2 | 5 | 6)
        || ops
            .iter()
            .filter(|op| op.operator().keyword() == b"Tr")
            .filter_map(number)
            .any(stroking);
    let width = ops
        .iter()
        .filter(|op| op.operator().keyword() == b"w")
        .filter_map(number)
        .fold(state.line_width, |a, b| a.max(b.abs()));
    let stroke = if strokes {
        width / 2.0 * max_scale(&state.ctm)
    } else {
        0.0
    };
    Ok(Some(
        em.max(state.text.font_size.abs() * max_scale(&state.ctm)) + stroke,
    ))
}

/// Whether every font a text object is set in by name (its state's at the start and every `Tf`
/// inside it) resolves through `resources` to a font that isn't Type 3; `false` when one is, or
/// one can't be read, so its glyphs could draw anywhere.
fn direct_fonts_plain(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    object: &ContentObject,
    resources: Option<&Dict>,
) -> Result<bool> {
    let ops = ir.operators().get(object.operators()).unwrap_or_default();
    let mut names: Vec<laminapdf_cos::Name> = object
        .state()
        .and_then(|s| s.text.font.as_ref())
        .and_then(|f| f.name.clone())
        .into_iter()
        .collect();
    names.extend(ops.iter().filter(|op| op.operator().keyword() == b"Tf").filter_map(
        |op| match op.operands().first() {
            Some(Object::Name(n)) => Some(n.clone()),
            _ => None,
        },
    ));
    if names.is_empty() {
        return Ok(false);
    }
    for name in names {
        let Some(font) = super::entry(doc, resources, "Font", name.as_bytes())? else {
            return Ok(false);
        };
        let Some(dict) = tolerant(doc.cos().deref(&font))?.and_then(|o| super::walk::dict_of(&o).cloned()) else {
            return Ok(false);
        };
        if super::walk::name(doc, &dict, "Subtype")?.as_deref() == Some(b"Type3") {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The smallest rectangle around a glyph's quad.
pub(super) fn quad_box(quad: &laminapdf_text::Quad) -> RectPt {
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
    unparsable: &mut BTreeSet<Vec<u32>>,
) -> Result<Option<(ContentOps, HiddenGlyphs)>> {
    // Content past the reader's operator limit costs the limit's work each time a page draws
    // it, and is parsed only once however many pages share it.
    let limit = usize::try_from(doc.cos().limits().max_content_operators()).unwrap_or(usize::MAX);
    let streams: Vec<u32> = page.contents()?.iter().map(|r| r.num).collect();
    if !streams.is_empty() && unparsable.contains(&streams) {
        budget.spend(limit)?;
        return Ok(None);
    }
    let mut ir = match ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) {
        Ok(ir) => ir,
        Err(e) if e.must_propagate() => return Err(e.into()),
        Err(laminapdf_cos::Error::LimitExceeded { .. }) => {
            budget.spend(limit)?;
            unparsable.insert(streams);
            return Ok(None);
        }
        Err(_) => {
            budget.charge()?;
            return Ok(None);
        }
    };
    let mut meter = Meter::default();
    let hidden = {
        let mut recorder = ir.recorder(page.frame()?);
        match laminapdf_extract::hidden_glyphs(doc, page, &mut Tee(&mut recorder, &mut meter), &CancelToken::new()) {
            Ok(hidden) => hidden,
            Err(ExtractError::Document(e)) if e.must_propagate() => return Err(e.into()),
            Err(_) => {
                // The work done before the content proved unreadable (an operator limit, say)
                // costs the budget all the same.
                budget.spend(meter.0)?;
                return Ok(None);
            }
        }
    };
    // The interpreter can't be stopped mid-walk, but its limits bound one page's work; the
    // page's operators and glyphs are charged once it ends.
    budget.spend(meter.0.saturating_add(hidden.text.glyphs.len()))?;
    Ok(Some((ir, hidden)))
}

/// A page as planned: its IR (recorded), what the writer needs of the page, and the boxes to
/// draw over the gaps covered text leaves.
pub(super) struct Planned {
    pub(super) ir: ContentOps,
    pub(super) page: laminapdf_cos::Page,
    pub(super) id: laminapdf_model::PageId,
    pub(super) boxes: Vec<OverlayBox>,
}

impl Planned {
    fn new(ir: ContentOps, page: &laminapdf_model::Page<'_>, boxes: Vec<OverlayBox>) -> Self {
        Self {
            ir,
            page: page.cos().clone(),
            id: page.id().clone(),
            boxes,
        }
    }
}

/// Plans page `index` of `pages`'s removals; with its IR (recorded) for the writer. `None` when the page's
/// content can't be read, which the plan keeps.
pub(super) fn plan_page(
    doc: &laminapdf_model::Document,
    pages: &laminapdf_model::Pages<'_>,
    index: usize,
    layers: &mut Layers,
    budget: &Budget,
    unparsable: &mut BTreeSet<Vec<u32>>,
) -> Result<(Plan, Option<Planned>)> {
    let mut plan = Plan::default();
    let Some(page) = pages.get(index) else {
        return Ok((plan, None));
    };
    let place = Place {
        holder: page.cos().obj_ref.map(|r| r.num),
        index: u32::try_from(index).ok(),
    };
    let frame = page.frame()?;
    let Some((ir, hidden)) = read(doc, &page, budget, unparsable)? else {
        plan.keep(KeptKind::UnreadableContent, place.holder, place.index, 1);
        return Ok((plan, None));
    };
    let resources = page.resources();
    let (op_states, seq_states) = marked_states(doc, &ir, resources, layers, budget, false)?;
    let owner = crate::content::object_owners(&ir);
    let text = Text::new(&ir, &hidden, &owner);
    let mut encoders = Encoders::default();
    let mut fonts: BTreeMap<ObjRef, bool> = BTreeMap::new();
    let mut tally = Tally::default();
    // Objects that stay, whose marked content must stay around them.
    let mut staying: Vec<ContentObjectId> = Vec::new();
    for object in ir.objects() {
        budget.charge()?;
        let (id, kind, range) = (object.id(), object.kind(), object.operators());
        let glyphs = text.objects.get(&id).map(Vec::as_slice).unwrap_or_default();
        let ink = text_ink(doc, &ir, object, glyphs, &hidden, &mut fonts, resources)?;
        let (off, near) = off_page(object, ink, &frame);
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
        plan.note_drawn(id, xobject, layers);
        if unfinished(&ir, object) {
            staying.push(id);
            continue;
        }
        if kind != ContentObjectKind::Text || glyphs.is_empty() {
            tally.near_edge += usize::from(near);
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
        let judged = judge_text(&op_states, &hidden, glyphs, (off, ink), &frame);
        tally.undecided += usize::from(judged.unsure);
        tally.near_edge += usize::from(near || judged.near_edge);
        let items: Vec<Removed> = judged.reasons.iter().map(|&(r, s)| place.item(r, None, s)).collect();
        let gone = judged.gone;
        if gone.iter().all(|g| *g) {
            delete(&mut plan, &ir, id, items, place, &mut staying);
        } else if gone.iter().any(|g| *g) {
            let shown = text.own(glyphs).map(|own| encoders.encoded(doc, &own, &text.read));
            match shown.transpose()?.flatten() {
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
    let clearable = !crate::content::borrows_page_resources(doc, page.cos());
    super::alternates::named_lists(doc, &ir, resources, &mut plan, place, clearable)?;
    tally.kept_text(&plan, &ir, &text, &owner);
    tally.list(&mut plan, place);
    // Last, once the sweep and the tally have read the exact-gap removal it replaces.
    let read = super::covered::Read::new(doc, &page, &ir, &hidden, &frame);
    let boxes = super::covered::relay_covered(read, &mut plan, place, budget)?;
    Ok((plan, Some(Planned::new(ir, &page, boxes))))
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
    let kept: BTreeSet<ContentObjectId> = staying.iter().copied().collect();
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
            // It stays, but the form it draws lost content.
            Some(o) if plan.holds.contains(&o.id()) => (last, last),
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
        if g > 0 && s > 0 && !hidden {
            partial(plan, ir, seq, index, &kept, owner, place);
        }
        if g > 0
            && let Some(name) = list_name(ir, seq)
        {
            plan.lists.entry(name.clone()).or_default().push(index);
        }
        // Emptied, but an object that stays holds one of its ends: its replacement text stays,
        // listed (a named list's is decided with the other sequences that name it).
        if emptied && !hidden && blocked.contains(&index) && inline_text(ir, seq) {
            plan.keep(KeptKind::AlternateTextKept, place.holder, place.index, 1);
        }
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

/// A sequence that keeps some of what it holds and loses the rest: its inline replacement text,
/// which could carry what went, goes from its property list; one in a `BDC` inside an object
/// that stays as it is stays and is listed.
fn partial(
    plan: &mut Plan,
    ir: &ContentOps,
    seq: &laminapdf_content::MarkedSequence,
    index: usize,
    kept: &BTreeSet<ContentObjectId>,
    owner: &[Option<usize>],
    place: Place,
) {
    let in_kept = owner
        .get(seq.begin)
        .copied()
        .flatten()
        .and_then(|o| ir.objects().get(o))
        .is_some_and(|o| kept.contains(&o.id()));
    match ir
        .operators()
        .get(seq.begin)
        .map(laminapdf_content::ContentOp::operands)
    {
        Some([_, Object::Dict(list), ..]) if replacement_text(list) => {
            if in_kept {
                plan.keep(KeptKind::AlternateTextKept, place.holder, place.index, 1);
            } else {
                plan.removal.cleared.insert(index);
                plan.alternate
                    .push(place.item(RemovedKind::AlternateText, None, "marked-content"));
            }
        }
        _ => {}
    }
}

/// Whether a sequence's inline property list holds replacement text.
fn inline_text(ir: &ContentOps, seq: &laminapdf_content::MarkedSequence) -> bool {
    matches!(
        ir.operators().get(seq.begin).map(laminapdf_content::ContentOp::operands),
        Some([_, Object::Dict(list), ..]) if replacement_text(list)
    )
}

/// The name of a sequence's property list in the resources, but for an `/OC` one, which names
/// a group or membership rather than a list with text.
fn list_name<'a>(ir: &'a ContentOps, seq: &laminapdf_content::MarkedSequence) -> Option<&'a laminapdf_cos::Name> {
    match ir
        .operators()
        .get(seq.begin)
        .map(laminapdf_content::ContentOp::operands)
    {
        Some([Object::Name(tag), Object::Name(name), ..]) if tag.as_bytes() != b"OC" => Some(name),
        _ => None,
    }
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
        }
        for run in &hidden.text.runs {
            let under = run
                .glyphs
                .clone()
                .any(|g| !goes(g) && hidden.under_annotations.get(g).copied().unwrap_or(false));
            self.under_annotations += usize::from(under);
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
