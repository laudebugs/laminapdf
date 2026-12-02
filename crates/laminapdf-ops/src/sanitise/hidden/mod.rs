//! [`StripHiddenContent`](super::StripHiddenContent)'s removals (E11 plan §2.3): content in
//! optional content groups the default configuration turns off, content wholly outside the
//! page, and text that `laminapdf reveal` counts as hidden by three of its flags (low
//! contrast, tiny, covered; never invisible text, which OCR layers are drawn in), then the off
//! groups out of `/OCProperties`. Within an off layer, what lies outside every object goes too,
//! and a marked-content sequence left with nothing that draws goes with its property list.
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
//! it on another page); text under an annotation's appearance; text under a blend mode; content
//! just outside the page whose ink may reach onto it; content that clips what follows or can't
//! be read; form fields' widgets in an off group; unapplied redactions; and a group still named
//! by what stays.
//!
//! [`page::plan_page`] and [`plan_form`] decide without writing, so the check after the removals
//! ([`residue`]) runs them again on the result: whatever they would still remove is residue.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{
    ContentObjectId, ContentObjectKind, ContentOps, ContentOwner, NotEditable, PageContentWriter, Removal, ResourceName,
};
use laminapdf_cos::{Dict, ObjRef, Object, Stream, tolerant};
use laminapdf_model::{AnnotSubtype, Kind, LaminaPdfId, OptionalContent, PageId, Visibility};

mod layers;
mod page;

use super::report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport};
use super::walk::{self, Budget};
use crate::annot::every_annotation;
use crate::error::Result;

#[cfg(test)]
thread_local! {
    /// How many times the page list was read, for the test that bounds it.
    pub(super) static PAGE_LISTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The document's pages, read once for many pages' work.
fn page_list(doc: &laminapdf_model::Document) -> Result<laminapdf_model::Pages<'_>> {
    #[cfg(test)]
    PAGE_LISTS.with(|n| n.set(n.get() + 1));
    Ok(doc.pages()?)
}

/// What the check after the removals needs: the configuration as it was before them, the
/// groups it turned off, and the ones kept because something that stays still names them.
#[derive(Debug)]
pub(super) struct Check {
    config: Option<OptionalContent>,
    off: BTreeSet<u32>,
    kept_groups: BTreeSet<u32>,
    /// The pages the strip found nothing on and left as they were, when it edited no form: the
    /// check needn't read them again.
    settled: BTreeSet<usize>,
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
/// decided (a name `/Properties` doesn't hold included), else visible. With `charge`, each
/// operator costs the budget a step; a page's are charged when the interpreter reads them.
fn marked_states(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    layers: &mut Layers,
    budget: &Budget,
    charge: bool,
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
        if charge {
            budget.charge()?;
        }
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
    /// Replacement text that goes with what it stood for.
    alternate: Vec<Removed>,
    /// The MCIDs that lose content, whose structure elements' replacement text goes.
    touched_mcids: BTreeSet<i64>,
}

impl Plan {
    /// How many things it would remove.
    fn size(&self) -> usize {
        self.removal.objects.len() + self.removal.glyphs.len() + self.removal.operators.len()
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
    // Malformed content is absent; content past a hard limit (the operator limit) costs the
    // limit's work, as a page's does.
    let ir = match laminapdf_cos::absent_if_malformed(ContentOps::from_parts(
        owner,
        vec![(Some(form), bytes)],
        doc.cos().limits(),
    )) {
        Ok(Some(ir)) => ir,
        Err(e) if e.must_propagate() => return Err(e.into()),
        unread => {
            if unread.is_err() {
                budget.spend(usize::try_from(doc.cos().limits().max_content_operators()).unwrap_or(usize::MAX))?;
            } else {
                budget.charge()?;
            }
            plan.keep(KeptKind::UnreadableContent, place.holder, None, 1);
            return Ok((plan, None));
        }
    };
    let resources = match stream.dict.get("Resources") {
        Some(value) => tolerant(doc.cos().deref(value))?.and_then(|r| r.as_dict().cloned()),
        None => None,
    };
    let (op_states, seq_states) = marked_states(doc, &ir, resources.as_ref(), layers, budget, true)?;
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
    let owner = page::owners(&ir);
    page::strays(&mut plan, &ir, &op_states, &owner);
    page::sweep(&mut plan, &ir, &seq_states, &staying, &owner, &BTreeMap::new(), place);
    // A form's MCIDs belong to the form's structure parent, whose replacement text this doesn't
    // clear: listed.
    if !plan.touched_mcids.is_empty() && stream.dict.contains_key("StructParents") {
        plan.keep(
            KeptKind::AlternateTextKept,
            Some(form.num),
            None,
            plan.touched_mcids.len(),
        );
    }
    plan.touched_mcids.clear();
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
/// which MCIDs went, and the replacement text of the elements whose content went cleared.
/// Returns the page when it changed.
fn write_page(
    doc: &mut laminapdf_model::Document,
    index: usize,
    mut plan: Plan,
    planned: page::Planned,
    report: &mut SanitiseReport,
    budget: &Budget,
) -> Result<Option<PageId>> {
    if plan.removal.is_empty() {
        return Ok(None);
    }
    let page::Planned { mut ir, page, id } = planned;
    let tagged_before = ir.drawn_mcids();
    let refused = ir.remove_content(&plan.removal);
    let place = u32::try_from(index).ok();
    finish_items(&mut plan, &refused, report, None, place);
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
        // An element whose content went may stand in for it with replacement text: it goes.
        let elements: BTreeSet<ObjRef> = plan.touched_mcids.iter().filter_map(|&m| tags.owner(m)).collect();
        tags.untag(doc, &gone)?;
        clear_alternates(doc, elements, place, report, budget)?;
    }
    Ok(Some(id))
}

/// How many levels up the structure tree [`clear_alternates`] climbs from one element.
const MAX_ANCESTORS: usize = 64;

/// Clears the replacement text (`/ActualText`, `/Alt`, `/E`) of `elements` and of every element
/// above them, up to the structure tree root: any of them could stand in for content that went.
/// Each element is read once, and a parent chain longer than [`MAX_ANCESTORS`] stops there.
fn clear_alternates(
    doc: &mut laminapdf_model::Document,
    elements: BTreeSet<ObjRef>,
    place: Option<u32>,
    report: &mut SanitiseReport,
    budget: &Budget,
) -> Result<()> {
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    for element in elements {
        let mut at = Some(element);
        let mut depth = 0;
        while let Some(current) = at.take() {
            if depth > MAX_ANCESTORS || !seen.insert(current.num) {
                break;
            }
            depth += 1;
            budget.charge()?;
            let Some(dict) = tolerant(doc.object(current.num))?.and_then(|o| walk::dict_of(&o).cloned()) else {
                break;
            };
            if walk::name(doc, &dict, "Type")?.as_deref() == Some(b"StructTreeRoot") {
                break;
            }
            if page::replacement_text(&dict) {
                crate::pages::edit_dict(doc, current, |d| {
                    for key in ["ActualText", "Alt", "E"] {
                        d.remove(key);
                    }
                })?;
                report.hidden_content.push(
                    Removed::new(RemovedKind::AlternateText, Some(current.num))
                        .at(place)
                        .of_subtype(Some("structure".to_owned())),
                );
            }
            at = dict.get("P").and_then(Object::as_ref);
        }
    }
    Ok(())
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
    report.hidden_content.append(&mut plan.alternate);
}

/// Applies a form's plan: the form's stream written again in place (so every page that draws
/// it loses the same content), with its own resources' names the removed content alone used
/// taken out of a copy of them, unless a form or Type 3 font it draws has no resources of its
/// own and borrows them.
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
        && !crate::content::borrows_resources(doc, &resources)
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

/// How many times one page is planned and written at most: removing an off layer's box can
/// leave white text on nothing, which the next pass takes.
const PASSES: usize = 3;

/// How many pages are planned on one reading of the page list: the list is read again for each
/// batch, since writing a page needs the document the list borrows.
const BATCH: usize = 64;

/// Plans and writes every page, in passes (see [`PASSES`]) and in batches of [`BATCH`].
/// What a page keeps comes from its last pass, but for replacement text an earlier pass couldn't
/// clear, which a later pass no longer sees once what it stood for has gone: that is carried,
/// once per page and object at the larger count. Returns the pages the first pass found nothing
/// on.
fn strip_pages(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    report: &mut SanitiseReport,
    touched: &mut BTreeSet<PageId>,
    budget: &Budget,
) -> Result<BTreeSet<usize>> {
    type Key = (Option<u32>, Option<u32>);
    let count = page_list(doc)?.len();
    let mut settled = BTreeSet::new();
    let mut unparsable = BTreeSet::new();
    let mut alternates: BTreeMap<usize, BTreeMap<Key, KeptItem>> = BTreeMap::new();
    let mut last: BTreeMap<usize, Vec<KeptItem>> = BTreeMap::new();
    let mut pending: Vec<usize> = (0..count).collect();
    for pass in 1..=PASSES {
        let mut next = Vec::new();
        for batch in pending.chunks(BATCH) {
            let planned = {
                let pages = page_list(doc)?;
                let mut out = Vec::with_capacity(batch.len());
                for &index in batch {
                    let (plan, planned) = page::plan_page(doc, &pages, index, layers, budget, &mut unparsable)?;
                    out.push((index, plan, planned));
                }
                out
            };
            for (index, mut plan, planned) in planned {
                let (carried, kept): (Vec<KeptItem>, Vec<KeptItem>) = std::mem::take(&mut plan.kept)
                    .into_iter()
                    .partition(|k| k.kind == KeptKind::AlternateTextKept);
                for item in carried {
                    let slot = alternates
                        .entry(index)
                        .or_default()
                        .entry((item.object, item.index))
                        .or_insert_with(|| item.clone());
                    slot.count = slot.count.max(item.count);
                }
                last.insert(index, kept);
                let removing = !plan.removal.is_empty();
                if pass == 1 && !removing && planned.is_some() {
                    settled.insert(index);
                }
                if let Some(planned) = planned {
                    touched.extend(write_page(doc, index, plan, planned, report, budget)?);
                }
                if removing && pass < PASSES {
                    next.push(index);
                }
            }
        }
        pending = next;
        if pending.is_empty() {
            break;
        }
    }
    for index in 0..count {
        report.hidden_kept.extend(last.remove(&index).unwrap_or_default());
        report
            .hidden_kept
            .extend(alternates.remove(&index).unwrap_or_default().into_values());
    }
    Ok(settled)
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
    let mut settled = strip_pages(doc, &mut layers, report, pages, budget)?;
    layers::annotations(doc, &mut layers, report, pages, budget)?;
    if forms_edited {
        pages.extend(doc.pages()?.iter().map(|p| p.id().clone()));
    }
    // An off group that something kept still names stays off, so what it hides stays hidden.
    let reached = walk::reachable(doc, budget, Some("OCProperties"))?;
    let kept_groups: BTreeSet<u32> = off.intersection(&reached).copied().collect();
    let gone: BTreeSet<u32> = off.difference(&kept_groups).copied().collect();
    layers::prune_properties(doc, &gone, budget)?;
    report.hidden_content.extend(
        gone.iter()
            .map(|n| Removed::new(RemovedKind::OptionalContentGroup, Some(*n))),
    );
    report.hidden_kept.extend(
        kept_groups
            .iter()
            .map(|n| KeptItem::new(KeptKind::LayerInUse, Some(*n), None, 1)),
    );
    if forms_edited {
        settled.clear();
    }
    Ok(Check {
        config,
        off,
        kept_groups,
        settled,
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
    let mut unparsable = BTreeSet::new();
    let pages = page_list(doc)?;
    for index in (0..pages.len()).filter(|i| !check.settled.contains(i)) {
        left += page::plan_page(doc, &pages, index, &mut layers, budget, &mut unparsable)?
            .0
            .size();
    }
    for (_, links) in every_annotation(doc)? {
        for link in links {
            budget.charge()?;
            let Some(r) = link.id.as_lamina_id().obj_ref() else {
                continue;
            };
            let Some(dict) = tolerant(doc.object(r.num))?.and_then(|o| walk::dict_of(&o).cloned()) else {
                continue;
            };
            if !matches!(link.subtype, AnnotSubtype::Widget | AnnotSubtype::Redact)
                && layers::annotation_state(doc, &dict, &mut layers, budget)? == Visibility::Hidden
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
        settled: BTreeSet::new(),
    })
}
