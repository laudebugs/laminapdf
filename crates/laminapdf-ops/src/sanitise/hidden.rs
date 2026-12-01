//! [`StripHiddenContent`](super::StripHiddenContent)'s removals (E11 plan §2.3): content in
//! optional content groups the default configuration turns off, content wholly outside the
//! page, and text that `laminapdf reveal` counts as hidden by three of its flags (low
//! contrast, tiny, covered; decided by the owner, #908), then the off groups out of
//! `/OCProperties`.
//!
//! Every page's content and every Form XObject is read once into the content IR and edited in
//! one pass ([`ContentOps::remove_content`]). A form is edited in place, so every page that
//! draws it loses the same content: a group's state belongs to the document, not to a page.
//! Text is judged glyph by glyph with `laminapdf-extract`'s flags, read in the same walk of
//! the content as the IR's states and boxes, and a glyph that goes leaves a `TJ` gap as wide as
//! it was, so the text around it stays where it was.
//!
//! What the removal can't decide or do stays and is listed as kept: invisible text (render mode
//! 3 or 7, which OCR'd scans draw their text in) and clipped text; content whose group can't be
//! decided ([`Visibility::Unknown`]); hidden text inside a Form XObject (the same form may show
//! it on another page); content that clips what follows or can't be read; form fields' widgets
//! in an off group; unapplied redactions (#907); and a group still named by what stays.
//!
//! [`plan_page`] and [`plan_form`] decide without writing, so the check after the removals
//! ([`residue`]) runs them again on the result: whatever they would still remove is residue.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{
    ContentObjectId, ContentObjectKind, ContentOps, ContentOwner, NotEditable, PageContentWriter, Removal,
    ResourceName, ShownGlyph,
};
use laminapdf_cos::{Dict, ObjRef, Object, Stream, tolerant};
use laminapdf_extract::{DropReason, ExtractError, HiddenGlyphs};
use laminapdf_model::{AnnotId, AnnotSubtype, Kind, LaminaPdfId, OptionalContent, PageId, Visibility};
use laminapdf_syntax::CancelToken;
use laminapdf_text::TextExtractor;

use super::annotations;
use super::report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport};
use super::walk::{self, Budget};
use crate::annot::every_annotation;
use crate::error::{Error, Result};

/// What the check after the removals needs: the configuration as it was before them, the
/// groups it turned off, and the ones kept because something that stays still names them.
#[derive(Debug)]
pub(super) struct Check {
    config: Option<OptionalContent>,
    off: BTreeSet<u32>,
    kept_groups: BTreeSet<u32>,
}

/// The groups' states, each object decided once.
struct Layers {
    config: Option<OptionalContent>,
    cache: BTreeMap<u32, Visibility>,
}

impl Layers {
    fn new(config: Option<OptionalContent>) -> Self {
        Self {
            config,
            cache: BTreeMap::new(),
        }
    }

    /// The state of the `/OC` value `oc`. Without `/OCProperties`, a viewer ignores `/OC`.
    fn state(&mut self, doc: &laminapdf_model::Document, oc: &Object, budget: &Budget) -> Result<Visibility> {
        let Some(config) = &self.config else {
            return Ok(Visibility::Visible);
        };
        let num = oc.as_ref().map(|r| r.num);
        if let Some(state) = num.and_then(|n| self.cache.get(&n)) {
            return Ok(*state);
        }
        budget.charge()?;
        let state = config.visibility(doc, oc)?;
        if let Some(n) = num {
            self.cache.insert(n, state);
        }
        Ok(state)
    }
}

/// Content inside both: hidden when either is, undecided when either is, else visible.
const fn within(outer: Visibility, inner: Visibility) -> Visibility {
    match (outer, inner) {
        (Visibility::Hidden, _) | (_, Visibility::Hidden) => Visibility::Hidden,
        (Visibility::Visible, Visibility::Visible) => Visibility::Visible,
        _ => Visibility::Unknown,
    }
}

/// The entry `name` of the resource category `category` of `resources`.
fn entry(
    doc: &laminapdf_model::Document,
    resources: Option<&Dict>,
    category: &str,
    name: &[u8],
) -> Result<Option<Object>> {
    let Some(entries) = resources.and_then(|r| r.get(category)) else {
        return Ok(None);
    };
    Ok(tolerant(doc.cos().deref(entries))?
        .as_deref()
        .and_then(Object::as_dict)
        .and_then(|d| d.iter().find(|(key, _)| key.as_bytes() == name))
        .map(|(_, value)| value.clone()))
}

/// Each operator's state and each marked sequence's: hidden inside an `/OC` sequence whose group
/// or membership is off (or one inside such a sequence), undecided inside one that can't be
/// decided (a name `/Properties` doesn't hold included), else visible.
fn marked_states(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Vec<Visibility>, Vec<Visibility>)> {
    let marked = ir.marked();
    let begins: BTreeMap<usize, usize> = marked.iter().enumerate().map(|(i, m)| (m.begin, i)).collect();
    let mut ends: BTreeMap<usize, usize> = BTreeMap::new();
    for m in marked {
        if let Some(end) = m.end {
            *ends.entry(end).or_insert(0) += 1;
        }
    }
    let mut sequences = vec![Visibility::Visible; marked.len()];
    let mut operators = Vec::with_capacity(ir.operators().len());
    let mut stack: Vec<Visibility> = Vec::new();
    for (i, op) in ir.operators().iter().enumerate() {
        budget.charge()?;
        if let Some(&seq) = begins.get(&i) {
            let own = match op.operands() {
                [Object::Name(tag), Object::Name(name), ..] if tag.as_bytes() == b"OC" => {
                    match entry(doc, resources, "Properties", name.as_bytes())? {
                        Some(value) => layers.state(doc, &value, budget)?,
                        None => Visibility::Unknown,
                    }
                }
                // An inline property list can't name a group (§8.11.3.2).
                [Object::Name(tag), ..] if tag.as_bytes() == b"OC" => Visibility::Unknown,
                _ => Visibility::Visible,
            };
            let state = within(stack.last().copied().unwrap_or(Visibility::Visible), own);
            if let Some(slot) = sequences.get_mut(seq) {
                *slot = state;
            }
            stack.push(state);
        }
        operators.push(stack.last().copied().unwrap_or(Visibility::Visible));
        if let Some(n) = ends.get(&i) {
            for _ in 0..*n {
                stack.pop();
            }
        }
    }
    Ok((operators, sequences))
}

/// What a plan removes from one content owner, and what it keeps.
#[derive(Debug, Default)]
struct Plan {
    removal: Removal,
    /// The report's items, by the object they come from.
    items: BTreeMap<ContentObjectId, Vec<Removed>>,
    kept: Vec<KeptItem>,
    /// The resources the removed objects name.
    dropped: BTreeSet<ResourceName>,
}

impl Plan {
    /// How many things it would remove.
    fn size(&self) -> usize {
        self.removal.objects.len() + self.removal.glyphs.len()
    }

    fn keep(&mut self, kind: KeptKind, object: Option<u32>, index: Option<u32>, count: usize) {
        if count > 0 {
            self.kept.push(KeptItem::new(kind, object, index, count));
        }
    }
}

/// Where an owner's content sits: the page's index and object, or the form's object.
#[derive(Debug, Clone, Copy)]
struct Place {
    holder: Option<u32>,
    index: Option<u32>,
}

impl Place {
    fn item(self, kind: RemovedKind, object: Option<u32>, subtype: &str) -> Removed {
        Removed::new(kind, object)
            .held_by(self.holder)
            .at(self.index)
            .of_subtype(Some(subtype.to_owned()))
    }
}

/// The name of what a content object draws, as the report's `subtype`.
const fn kind_name(kind: ContentObjectKind) -> &'static str {
    match kind {
        ContentObjectKind::Text => "text",
        ContentObjectKind::Path => "path",
        ContentObjectKind::Image => "image",
        ContentObjectKind::Form => "form",
        ContentObjectKind::Shading => "shading",
        _ => "xobject",
    }
}

/// The reason a glyph goes, as the report's `subtype`; `None` for one that stays.
const fn text_reason(reason: Option<DropReason>) -> Option<&'static str> {
    match reason {
        Some(DropReason::OffPage) => Some("off-page"),
        Some(DropReason::Tiny) => Some("tiny"),
        Some(DropReason::LowContrast) => Some("low-contrast"),
        Some(DropReason::Covered) => Some("covered"),
        _ => None,
    }
}

/// The state of the XObject a `Do` draws, by its own `/OC`.
fn xobject_state(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    range: &std::ops::Range<usize>,
    resources: Option<&Dict>,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Visibility, Option<u32>)> {
    let last = range.end.checked_sub(1).and_then(|i| ir.operators().get(i));
    let Some(Object::Name(name)) = last.and_then(|op| op.operands().first()) else {
        return Ok((Visibility::Visible, None));
    };
    let Some(value) = entry(doc, resources, "XObject", name.as_bytes())? else {
        return Ok((Visibility::Visible, None));
    };
    let number = walk::number(&value);
    let Some(resolved) = tolerant(doc.cos().deref(&value))? else {
        return Ok((Visibility::Visible, number));
    };
    let oc = walk::dict_of(&resolved).and_then(|d| d.get("OC")).cloned();
    Ok(match oc {
        Some(oc) => (layers.state(doc, &oc, budget)?, number),
        None => (Visibility::Visible, number),
    })
}

/// Plans the deletion of a whole object, unless it clips what follows: then it stays, with the
/// marked content around it (`staying`), and is listed as kept.
fn delete(
    plan: &mut Plan,
    ir: &ContentOps,
    id: ContentObjectId,
    items: Vec<Removed>,
    place: Place,
    staying: &mut Vec<ContentObjectId>,
) {
    if ir.removal_refusal(id).is_some() {
        plan.keep(KeptKind::NotRemovable, place.holder, place.index, 1);
        staying.push(id);
        return;
    }
    plan.removal.objects.insert(id);
    plan.dropped.extend(ir.object_resource_names(id));
    plan.items.insert(id, items);
}

/// What the page's text tells about one text object: its glyphs (indices into the page's) and
/// the operator that shows each.
struct PageText<'h> {
    hidden: &'h HiddenGlyphs,
    /// Each object's glyphs with the operator that shows each.
    glyphs: BTreeMap<ContentObjectId, Vec<(usize, usize)>>,
}

impl<'h> PageText<'h> {
    /// Ties each glyph to the object and the operator that show it: the IR's recorder saw the
    /// same show operators, in the same order, as the glyphs count them.
    fn new(ir: &ContentOps, hidden: &'h HiddenGlyphs) -> Self {
        let shows = ir.show_owners();
        // Each object's show operators, in order.
        let mut show_ops: BTreeMap<ContentObjectId, Vec<usize>> = BTreeMap::new();
        for object in ir.objects().iter().filter(|o| o.kind() == ContentObjectKind::Text) {
            let range = object.operators();
            let ops = ir.operators().get(range.clone()).unwrap_or_default();
            show_ops.insert(
                object.id(),
                ops.iter()
                    .enumerate()
                    .filter(|(_, op)| matches!(op.operator().keyword(), b"Tj" | b"TJ" | b"'" | b"\""))
                    .map(|(k, _)| range.start + k)
                    .collect(),
            );
        }
        // For each show the page ran, its place among its object's shows.
        let mut seen: BTreeMap<ContentObjectId, usize> = BTreeMap::new();
        let local: Vec<Option<(ContentObjectId, usize)>> = shows
            .iter()
            .map(|owner| {
                owner.map(|id| {
                    let n = seen.entry(id).or_insert(0);
                    *n += 1;
                    (id, *n - 1)
                })
            })
            .collect();
        let mut glyphs: BTreeMap<ContentObjectId, Vec<(usize, usize)>> = BTreeMap::new();
        for (index, glyph) in hidden.text.glyphs.iter().enumerate() {
            let owner = usize::try_from(glyph.show)
                .ok()
                .and_then(|s| local.get(s).copied().flatten());
            if let Some((id, k)) = owner
                && let Some(&op) = show_ops.get(&id).and_then(|ops| ops.get(k))
            {
                glyphs.entry(id).or_default().push((index, op));
            }
        }
        Self { hidden, glyphs }
    }
}

/// The glyphs of a text object as [`ContentOps::remove_content`] takes them, from each glyph's
/// font; `None` when a font is direct or can't be read, or the text is vertical.
fn shown(
    doc: &laminapdf_model::Document,
    text: &PageText<'_>,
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

/// Lists the page's hidden text that stays whatever the plan does: hidden text drawn inside a
/// form (the form may show it elsewhere), and invisible and clipped runs.
fn count_kept_text(
    plan: &mut Plan,
    ir: &ContentOps,
    hidden: &HiddenGlyphs,
    place: Place,
    budget: &Budget,
) -> Result<()> {
    let in_forms = hidden
        .reasons
        .iter()
        .zip(&hidden.text.glyphs)
        .filter(|(r, g)| {
            text_reason(**r).is_some()
                && usize::try_from(g.show)
                    .ok()
                    .and_then(|s| ir.show_owners().get(s))
                    .is_none_or(Option::is_none)
        })
        .count();
    plan.keep(KeptKind::HiddenTextInForm, place.holder, place.index, in_forms);
    for run in &hidden.text.runs {
        budget.charge()?;
        match hidden.reasons.get(run.glyphs.start).copied().flatten() {
            Some(DropReason::Invisible) => plan.keep(KeptKind::InvisibleText, place.holder, place.index, 1),
            Some(DropReason::Clipped) => plan.keep(KeptKind::ClippedText, place.holder, place.index, 1),
            _ => {}
        }
    }
    Ok(())
}

/// A text object's glyphs judged one by one: what its layer hides, what lies wholly off the page
/// (`off_page`, the object's box), and what reveal's low-contrast, tiny and covered flags hide;
/// never invisible text by its flag. Returns which glyphs go, the report's reasons, and whether a
/// glyph that stays is in a layer that can't be decided.
fn judge_text(
    op_states: &[Visibility],
    hidden: &HiddenGlyphs,
    glyphs: &[(usize, usize)],
    off_page: bool,
) -> (Vec<bool>, BTreeSet<(RemovedKind, &'static str)>, bool) {
    let mut reasons = BTreeSet::new();
    let mut gone = Vec::with_capacity(glyphs.len());
    let mut unsure = false;
    for &(g, op) in glyphs {
        let layer = op_states.get(op).copied().unwrap_or(Visibility::Visible);
        let flag = text_reason(hidden.reasons.get(g).copied().flatten());
        let goes = if layer == Visibility::Hidden {
            reasons.insert((RemovedKind::LayerContent, "text"));
            true
        } else if off_page {
            reasons.insert((RemovedKind::OffPageContent, "text"));
            true
        } else if let Some(flag) = flag {
            reasons.insert((RemovedKind::HiddenText, flag));
            true
        } else {
            unsure |= layer == Visibility::Unknown;
            false
        };
        gone.push(goes);
    }
    (gone, reasons, unsure)
}

/// Plans page `index`'s removals; with its IR (recorded) for the writer. `None` when the page's
/// content can't be read, which the plan keeps.
fn plan_page(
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
    let Some(mut ir) = tolerant(ContentOps::read_page(
        doc,
        page.cos(),
        ContentOwner::Page(page.id().clone()),
    ))?
    else {
        plan.keep(KeptKind::UnreadableContent, place.holder, place.index, 1);
        return Ok((plan, None));
    };
    let hidden = {
        let mut recorder = ir.recorder(frame);
        match laminapdf_extract::hidden_glyphs(doc, &page, &mut recorder, &CancelToken::new()) {
            Ok(hidden) => hidden,
            Err(ExtractError::Document(e)) if e.must_propagate() => return Err(e.into()),
            Err(_) => {
                plan.keep(KeptKind::UnreadableContent, place.holder, place.index, 1);
                return Ok((plan, None));
            }
        }
    };
    let resources = page.resources();
    let (op_states, seq_states) = marked_states(doc, &ir, resources, layers, budget)?;
    let text = PageText::new(&ir, &hidden);
    count_kept_text(&mut plan, &ir, &hidden, place, budget)?;
    let (width, height) = (frame.width(), frame.height());
    let mut extractor = TextExtractor::new();
    let mut encoders = BTreeMap::new();
    let mut undecided = 0;
    // Objects that stay, whose marked content must stay around them.
    let mut staying: Vec<ContentObjectId> = Vec::new();
    for object in ir.objects() {
        budget.charge()?;
        let (id, kind, range) = (object.id(), object.kind(), object.operators());
        let off_page = object.bounds().is_some_and(|b| b.outside_page(width, height));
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
        let glyphs = text.glyphs.get(&id).map(Vec::as_slice).unwrap_or_default();
        if kind != ContentObjectKind::Text || glyphs.is_empty() {
            let reason = match state {
                Visibility::Hidden => Some(RemovedKind::LayerContent),
                _ if off_page => Some(RemovedKind::OffPageContent),
                Visibility::Unknown => {
                    undecided += 1;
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
        let (gone, reasons, unsure) = judge_text(&op_states, &hidden, glyphs, off_page);
        undecided += usize::from(unsure);
        let items: Vec<Removed> = reasons.iter().map(|&(r, s)| place.item(r, None, s)).collect();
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
            staying.push(id);
        }
    }
    plan.keep(KeptKind::UndecidedLayer, place.holder, place.index, undecided);
    sequences(&mut plan, &ir, &seq_states, &staying);
    Ok((plan, Some(ir)))
}

/// The hidden sequences whose marked-content operators go: none that holds an object that
/// stays, so what stays keeps the group that hides it.
fn sequences(plan: &mut Plan, ir: &ContentOps, states: &[Visibility], staying: &[ContentObjectId]) {
    let blocked: BTreeSet<usize> = staying
        .iter()
        .filter_map(|id| ir.object(*id))
        .flat_map(|o| o.marked().iter().copied())
        .collect();
    plan.removal.sequences = states
        .iter()
        .enumerate()
        .filter(|(i, s)| **s == Visibility::Hidden && !blocked.contains(i))
        .map(|(i, _)| i)
        .collect();
    // The property lists the dropped sequences name go from the resources with them.
    for seq in plan.removal.sequences.iter().filter_map(|&i| ir.marked().get(i)) {
        if let Some(Object::Name(name)) = ir.operators().get(seq.begin).and_then(|op| op.operands().get(1)) {
            plan.dropped.insert(ResourceName::new("Properties", name.clone()));
        }
    }
}

/// Plans a Form XObject's removals: what its own groups hide (its text whole, since a form has
/// no page to measure it on). With the IR for the writer; `None` when it can't be read.
fn plan_form(
    doc: &laminapdf_model::Document,
    form: ObjRef,
    stream: &Stream,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Plan, Option<ContentOps>)> {
    let mut plan = Plan::default();
    let place = Place {
        holder: Some(form.num),
        index: None,
    };
    let Some(bytes) = tolerant(doc.cos().decode_stream(stream))? else {
        plan.keep(KeptKind::UnreadableContent, place.holder, None, 1);
        return Ok((plan, None));
    };
    let owner = ContentOwner::Form(LaminaPdfId::object(Kind::Page, form));
    let Some(ir) = tolerant(ContentOps::from_parts(
        owner,
        vec![(Some(form), bytes)],
        doc.cos().limits(),
    ))?
    else {
        plan.keep(KeptKind::UnreadableContent, place.holder, None, 1);
        return Ok((plan, None));
    };
    let resources = match stream.dict.get("Resources") {
        Some(value) => tolerant(doc.cos().deref(value))?.and_then(|r| r.as_dict().cloned()),
        None => None,
    };
    let (op_states, seq_states) = marked_states(doc, &ir, resources.as_ref(), layers, budget)?;
    let mut undecided = 0;
    let mut staying = Vec::new();
    for object in ir.objects() {
        budget.charge()?;
        let (id, kind, range) = (object.id(), object.kind(), object.operators());
        let states = op_states.get(range.clone()).unwrap_or_default();
        let mut state = if states.iter().all(|s| *s == Visibility::Hidden) && !states.is_empty() {
            Visibility::Hidden
        } else if states.iter().any(|s| *s != Visibility::Visible) {
            Visibility::Unknown
        } else {
            Visibility::Visible
        };
        let mut xobject = None;
        if matches!(
            kind,
            ContentObjectKind::Form | ContentObjectKind::Image | ContentObjectKind::XObject
        ) {
            let (own, number) = xobject_state(doc, &ir, &range, resources.as_ref(), layers, budget)?;
            state = within(state, own);
            xobject = number;
        }
        match state {
            Visibility::Hidden => delete(
                &mut plan,
                &ir,
                id,
                vec![place.item(RemovedKind::LayerContent, xobject, kind_name(kind))],
                place,
                &mut staying,
            ),
            Visibility::Unknown => {
                undecided += 1;
                staying.push(id);
            }
            _ => staying.push(id),
        }
    }
    plan.keep(KeptKind::UndecidedLayer, place.holder, None, undecided);
    sequences(&mut plan, &ir, &seq_states, &staying);
    Ok((plan, Some(ir)))
}

/// Every Form XObject in the document, by object number.
fn forms(doc: &laminapdf_model::Document, budget: &Budget) -> Result<Vec<(ObjRef, Stream)>> {
    let mut out = Vec::new();
    for (num, object) in walk::every_object(doc, budget)? {
        if let Object::Stream(stream) = &*object
            && walk::name(doc, &stream.dict, "Subtype")?.as_deref() == Some(b"Form")
        {
            out.push((walk::object_ref(doc, num), stream.clone()));
        }
    }
    Ok(out)
}

/// Applies a page's plan: its content written again, the resources only the removed content
/// named taken out (unless a form or Type 3 font borrows the page's), the structure tree told
/// which MCIDs went. Returns the items it removed and the plan's kept items.
fn write_page(
    doc: &mut laminapdf_model::Document,
    index: usize,
    mut plan: Plan,
    mut ir: ContentOps,
    report: &mut SanitiseReport,
) -> Result<Option<PageId>> {
    report.hidden_kept.append(&mut plan.kept);
    if plan.removal.is_empty() {
        return Ok(None);
    }
    let (page, id) = {
        let pages = doc.pages()?;
        let page = pages
            .get(index)
            .ok_or(Error::InvalidOp("a page went while sanitising"))?;
        (page.cos().clone(), page.id().clone())
    };
    let tagged_before = ir.drawn_mcids();
    let refused = ir.remove_content(&plan.removal);
    finish_items(&mut plan, &refused, report, None, u32::try_from(index).ok());
    let prune = !crate::content::borrows_page_resources(doc, &page);
    let mut writer = PageContentWriter::new(doc.cos_mut().edit(), &page)?;
    writer.write_parts(&ir, &ir.encode())?;
    if prune {
        let named = ir.resource_names();
        plan.dropped.retain(|n| !named.contains(n));
        writer.remove_resources(&plan.dropped)?;
    }
    drop(writer);
    let gone = crate::content::gone(&tagged_before, &ir.drawn_mcids());
    if let Some(tags) = crate::content::PageTags::read(doc, &id)? {
        tags.untag(doc, &gone)?;
    }
    Ok(Some(id))
}

/// Moves the plan's items into the report, but for the objects the removal refused, which are
/// kept instead.
fn finish_items(
    plan: &mut Plan,
    refused: &[(ContentObjectId, NotEditable)],
    report: &mut SanitiseReport,
    holder: Option<u32>,
    index: Option<u32>,
) {
    for (id, _) in refused {
        plan.items.remove(id);
        report
            .hidden_kept
            .push(KeptItem::new(KeptKind::NotRemovable, holder, index, 1));
    }
    report
        .hidden_content
        .extend(std::mem::take(&mut plan.items).into_values().flatten());
}

/// Applies a form's plan: the form's stream written again in place (so every page that draws
/// it loses the same content), with its own resources' names the removed content alone used
/// taken out of a copy of them.
fn write_form(
    doc: &mut laminapdf_model::Document,
    form: ObjRef,
    stream: &Stream,
    mut plan: Plan,
    mut ir: ContentOps,
    report: &mut SanitiseReport,
) -> Result<bool> {
    report.hidden_kept.append(&mut plan.kept);
    if plan.removal.is_empty() {
        return Ok(false);
    }
    let refused = ir.remove_content(&plan.removal);
    finish_items(&mut plan, &refused, report, Some(form.num), None);
    let bytes: Vec<u8> = ir
        .encode_every_part()
        .parts
        .iter()
        .filter_map(|p| p.bytes())
        .flat_map(<[u8]>::to_vec)
        .collect();
    let mut dict = stream.dict.clone();
    for key in ["Filter", "DecodeParms", "Length", "DL"] {
        dict.remove(key);
    }
    let named = ir.resource_names();
    plan.dropped.retain(|n| !named.contains(n));
    if !plan.dropped.is_empty()
        && let Some(value) = stream.dict.get("Resources")
        && let Some(Object::Dict(mut resources)) = tolerant(doc.cos().deref(value))?.as_deref().cloned()
    {
        for category in plan.dropped.iter().map(|n| n.category).collect::<BTreeSet<_>>() {
            let Some(sub) = resources.get(category) else { continue };
            let Some(Object::Dict(old)) = tolerant(doc.cos().deref(sub))?.as_deref().cloned() else {
                continue;
            };
            let entries: Dict = old
                .iter()
                .filter(|(k, _)| !plan.dropped.iter().any(|n| n.category == category && n.name == **k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            resources.insert(category, Object::Dict(entries));
        }
        dict.insert("Resources", Object::Dict(resources));
    }
    doc.cos_mut()
        .edit()
        .set(form, Object::Stream(Stream::flate(dict, &bytes)))?;
    Ok(true)
}

/// Removes the annotations an off group hides, but for form fields' widgets, which stay;
/// unapplied redactions are listed as kept (#907).
fn annotations(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    report: &mut SanitiseReport,
    pages: &mut BTreeSet<PageId>,
    budget: &Budget,
) -> Result<()> {
    let all = every_annotation(doc)?;
    let mut doomed: BTreeSet<AnnotId> = BTreeSet::new();
    for (index, (_, links)) in all.iter().enumerate() {
        let index = u32::try_from(index).ok();
        for link in links {
            budget.charge()?;
            let object = link.id.as_lamina_id().obj_ref();
            let number = object.map(|r| r.num);
            if link.subtype == AnnotSubtype::Redact {
                report
                    .hidden_kept
                    .push(KeptItem::new(KeptKind::RedactionMark, number, index, 1));
            }
            let Some(r) = object else { continue };
            let Some(dict) = tolerant(doc.object(r.num))?.and_then(|o| walk::dict_of(&o).cloned()) else {
                continue;
            };
            let Some(oc) = dict.get("OC") else { continue };
            match layers.state(doc, oc, budget)? {
                Visibility::Hidden if link.subtype == AnnotSubtype::Widget => {
                    report
                        .hidden_kept
                        .push(KeptItem::new(KeptKind::FormField, number, index, 1));
                }
                Visibility::Hidden => {
                    doomed.insert(link.id.clone());
                }
                Visibility::Unknown => {
                    report
                        .hidden_kept
                        .push(KeptItem::new(KeptKind::UndecidedLayer, number, index, 1));
                }
                _ => {}
            }
        }
    }
    if doomed.is_empty() {
        return Ok(());
    }
    let (removed, touched) = annotations::remove(doc, |l| doomed.contains(&l.id), false, budget)?;
    report.hidden_content.extend(removed);
    pages.extend(touched);
    Ok(())
}

/// Takes the groups `gone` out of `/OCProperties`: `/OCGs`, and each configuration's `/ON`,
/// `/OFF`, `/Order` (an order's nested arrays left without a group go too), `/RBGroups`,
/// `/Locked` and `/AS` usage lists. The pieces are written back as direct objects of a new
/// `/OCProperties`; without a group left, `/OCProperties` goes.
fn prune_properties(doc: &mut laminapdf_model::Document, gone: &BTreeSet<u32>, budget: &Budget) -> Result<()> {
    if gone.is_empty() {
        return Ok(());
    }
    let catalog = doc.catalog()?;
    let Some(value) = catalog.get("OCProperties") else {
        return Ok(());
    };
    let Some(Object::Dict(mut properties)) = tolerant(doc.cos().deref(value))?.as_deref().cloned() else {
        return Ok(());
    };
    let resolve = |doc: &laminapdf_model::Document, value: &Object| -> Result<Option<Object>> {
        Ok(tolerant(doc.cos().deref(value))?.as_deref().cloned())
    };
    let groups = match properties.get("OCGs").map(|v| resolve(doc, v)).transpose()?.flatten() {
        Some(Object::Array(items)) => prune_array(doc, &items, gone, budget, 0)?,
        _ => Vec::new(),
    };
    if groups.is_empty() {
        laminapdf_model::set_catalog_entry(&mut doc.cos_mut().edit(), "OCProperties", None)?;
        return Ok(());
    }
    properties.insert("OCGs", Object::Array(groups));
    let prune_config = |doc: &laminapdf_model::Document, config: &Object| -> Result<Object> {
        let Some(Object::Dict(mut d)) = resolve(doc, config)? else {
            return Ok(config.clone());
        };
        for key in ["ON", "OFF", "Order", "RBGroups", "Locked"] {
            if let Some(Some(Object::Array(items))) = d.get(key).map(|v| resolve(doc, v)).transpose()? {
                d.insert(key, Object::Array(prune_array(doc, &items, gone, budget, 0)?));
            }
        }
        if let Some(Some(Object::Array(usages))) = d.get("AS").map(|v| resolve(doc, v)).transpose()? {
            let mut out = Vec::with_capacity(usages.len());
            for usage in usages {
                budget.charge()?;
                if let Some(Object::Dict(mut u)) = resolve(doc, &usage)? {
                    if let Some(Some(Object::Array(items))) = u.get("OCGs").map(|v| resolve(doc, v)).transpose()? {
                        u.insert("OCGs", Object::Array(prune_array(doc, &items, gone, budget, 0)?));
                    }
                    out.push(Object::Dict(u));
                }
            }
            d.insert("AS", Object::Array(out));
        }
        Ok(Object::Dict(d))
    };
    if let Some(d) = properties.get("D").cloned() {
        let d = prune_config(doc, &d)?;
        properties.insert("D", d);
    }
    if let Some(Some(Object::Array(configs))) = properties.get("Configs").map(|v| resolve(doc, v)).transpose()? {
        let mut out = Vec::with_capacity(configs.len());
        for config in configs {
            budget.charge()?;
            out.push(prune_config(doc, &config)?);
        }
        properties.insert("Configs", Object::Array(out));
    }
    laminapdf_model::set_catalog_entry(
        &mut doc.cos_mut().edit(),
        "OCProperties",
        Some(Object::Dict(properties)),
    )?;
    Ok(())
}

/// `items` without references to `gone`; a nested array is pruned too, and goes when no group is
/// left in it (a label alone names nothing).
fn prune_array(
    doc: &laminapdf_model::Document,
    items: &[Object],
    gone: &BTreeSet<u32>,
    budget: &Budget,
    depth: usize,
) -> Result<Vec<Object>> {
    budget.charge()?;
    if depth > 64 {
        return Err(Error::SanitiseLimit);
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if item.as_ref().is_some_and(|r| gone.contains(&r.num)) {
            continue;
        }
        let nested = match item {
            Object::Array(inner) => Some(inner.clone()),
            Object::Ref(_) => match tolerant(doc.cos().deref(item))?.as_deref() {
                Some(Object::Array(inner)) => Some(inner.clone()),
                _ => None,
            },
            _ => None,
        };
        match nested {
            Some(inner) => {
                let pruned = prune_array(doc, &inner, gone, budget, depth + 1)?;
                if pruned.iter().any(|o| !matches!(o, Object::String(_))) {
                    out.push(Object::Array(pruned));
                }
            }
            None => out.push(item.clone()),
        }
    }
    Ok(out)
}

/// Removes the hidden content, listing what it removed and what it kept in `report`, and
/// returns what the check after the removals needs.
pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    pages: &mut BTreeSet<PageId>,
    budget: &Budget,
) -> Result<Check> {
    let config = doc.optional_content()?;
    let off = config.as_ref().map(OptionalContent::off_groups).unwrap_or_default();
    let mut layers = Layers::new(config.clone());
    let mut forms_edited = false;
    for (form, stream) in forms(doc, budget)? {
        let (plan, ir) = plan_form(doc, form, &stream, &mut layers, budget)?;
        match ir {
            Some(ir) => forms_edited |= write_form(doc, form, &stream, plan, ir, report)?,
            None => report.hidden_kept.extend(plan.kept),
        }
    }
    let count = doc.pages()?.len();
    for index in 0..count {
        let (plan, ir) = plan_page(doc, index, &mut layers, budget)?;
        match ir {
            Some(ir) => pages.extend(write_page(doc, index, plan, ir, report)?),
            None => report.hidden_kept.extend(plan.kept),
        }
    }
    annotations(doc, &mut layers, report, pages, budget)?;
    if forms_edited {
        pages.extend(doc.pages()?.iter().map(|p| p.id().clone()));
    }
    // An off group that something kept still names stays off, so what it hides stays hidden.
    let reached = walk::reachable(doc, budget, Some("OCProperties"))?;
    let kept_groups: BTreeSet<u32> = off.intersection(&reached).copied().collect();
    let gone: BTreeSet<u32> = off.difference(&kept_groups).copied().collect();
    prune_properties(doc, &gone, budget)?;
    report.hidden_content.extend(
        gone.iter()
            .map(|n| Removed::new(RemovedKind::OptionalContentGroup, Some(*n))),
    );
    report.hidden_kept.extend(
        kept_groups
            .iter()
            .map(|n| KeptItem::new(KeptKind::LayerInUse, Some(*n), None, 1)),
    );
    Ok(Check {
        config,
        off,
        kept_groups,
    })
}

/// What the removals left that they should have taken: an off group the document still
/// reaches or still turns off (one kept aside), and anything the plans, run again with the
/// configuration as it was before the removals, would still remove.
pub(super) fn residue(doc: &laminapdf_model::Document, check: &Check, budget: &Budget) -> Result<usize> {
    let reached = walk::reachable(doc, budget, None)?;
    let mut left = check
        .off
        .iter()
        .filter(|g| reached.contains(g) && !check.kept_groups.contains(g))
        .count();
    if let Some(now) = doc.optional_content()? {
        left += now
            .off_groups()
            .iter()
            .filter(|g| !check.kept_groups.contains(g))
            .count();
    }
    let mut layers = Layers::new(check.config.clone());
    for (form, stream) in forms(doc, budget)? {
        left += plan_form(doc, form, &stream, &mut layers, budget)?.0.size();
    }
    for index in 0..doc.pages()?.len() {
        left += plan_page(doc, index, &mut layers, budget)?.0.size();
    }
    for (_, links) in every_annotation(doc)? {
        for link in links {
            budget.charge()?;
            let Some(r) = link.id.as_lamina_id().obj_ref() else {
                continue;
            };
            let oc = tolerant(doc.object(r.num))?.and_then(|o| walk::dict_of(&o).and_then(|d| d.get("OC").cloned()));
            if link.subtype != AnnotSubtype::Widget
                && let Some(oc) = oc
                && layers.state(doc, &oc, budget)? == Visibility::Hidden
            {
                left += 1;
            }
        }
    }
    Ok(left)
}

/// The check of a document whose hidden content was never removed: what [`residue`] finds then
/// is everything [`strip`] would take.
#[cfg(test)]
pub(super) fn unremoved(doc: &laminapdf_model::Document) -> Result<Check> {
    let config = doc.optional_content()?;
    let off = config.as_ref().map(OptionalContent::off_groups).unwrap_or_default();
    Ok(Check {
        config,
        off,
        kept_groups: BTreeSet::new(),
    })
}
