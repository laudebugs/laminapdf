//! [`StripHiddenContent`](super::StripHiddenContent)'s removals (E11 plan §2.3): content in
//! optional content groups the default configuration turns off, content and annotations wholly
//! outside the page, and text that `laminapdf reveal` counts as hidden by three of its flags (low
//! contrast, tiny, covered; never invisible text, which OCR layers are drawn in), then the off
//! groups out of `/OCProperties`. Within an off layer, what lies outside every object goes too,
//! and a marked-content sequence left with nothing that draws goes with its property list.
//!
//! Every page's content, Form XObject, tiling pattern and Type 3 glyph procedure is read once
//! into the content IR and edited in one pass ([`ContentOps::remove_content`]). All but a page
//! are edited where they are ([`streams`]), so everything that draws one loses the same content:
//! a group's state belongs to the document, not to a page.
//! Text is judged glyph by glyph with `laminapdf-extract`'s flags, read in the same walk of
//! the content as the IR's states and boxes, and a glyph that goes leaves a `TJ` gap as wide as
//! it was, so the text around it stays where it was.
//!
//! What the removal can't decide or do stays and is listed as kept: invisible text (render mode
//! 3 or 7, which OCR'd scans draw their text in) and clipped text; content whose group can't be
//! decided ([`Visibility::Unknown`]); hidden text inside a Form XObject that some other drawing
//! of the form shows or may show ([`form_text`]); text under an annotation's appearance; text under a blend mode; content
//! just outside the page whose ink may reach onto it; content that clips what follows or can't
//! be read; form fields' widgets in an off group or off the page; unapplied redactions; and a
//! group still named
//! by what stays.
//!
//! [`page::plan_page`] and [`streams`]' plans decide without writing, so the check after the removals
//! ([`residue`]) runs them again on the result: whatever they would still remove is residue.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{
    ContentObjectId, ContentObjectKind, ContentOps, NotEditable, PageContentWriter, Removal, ResourceName,
};
use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_model::{OptionalContent, PageId, Visibility};

mod alternates;
mod covered;
mod form_text;
mod layers;
mod page;
mod streams;

use super::report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport};
use super::walk::{self, Budget};
use crate::annot::every_annotation;
use crate::error::Result;
use alternates::Aftermath;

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
    /// The pages the strip found nothing on and left as they were, when it edited no form,
    /// pattern or glyph procedure: the check needn't read them again.
    settled: BTreeSet<usize>,
    /// The forms that keep text some drawing hides: nothing more is asked of them.
    kept_forms: BTreeSet<u32>,
    /// What [`Layers::inherits_clip`] found, if the strip asked: the check's plans must
    /// answer the same way even once the strip has removed what showed it.
    clip_inherited: Option<bool>,
}

/// The groups' states, each object decided once.
struct Layers {
    config: Option<OptionalContent>,
    cache: BTreeMap<u32, Visibility>,
    /// Looked up at most once, by [`Layers::inherits_clip`].
    clip_inherited: Option<bool>,
    /// The forms that lost content, or draw one that did: what stands in for a drawing of one
    /// loses it too. Empty until the streams outside the pages are written.
    lost: BTreeSet<u32>,
}

impl Layers {
    fn new(config: Option<OptionalContent>) -> Self {
        Self {
            config,
            cache: BTreeMap::new(),
            clip_inherited: None,
            lost: BTreeSet::new(),
        }
    }

    /// Whether a form or glyph procedure may be drawn with a clipping text rendering mode in
    /// effect: whether any content draws an `XObject` after setting one. The whole document is
    /// read for it, once, the first time a text object needs the answer.
    fn inherits_clip(&mut self, doc: &laminapdf_model::Document, budget: &Budget) -> Result<bool> {
        if let Some(known) = self.clip_inherited {
            return Ok(known);
        }
        let found = streams::draws_clipping(doc, budget)?;
        self.clip_inherited = Some(found);
        Ok(found)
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
    /// The named property lists of the sequences that lose content, each with those
    /// sequences, as ascending indices into [`ContentOps::marked`].
    lists: BTreeMap<laminapdf_cos::Name, Vec<usize>>,
    /// The entries of a page's `/Properties` to write again without their replacement text.
    cleared_lists: Vec<alternates::Cleared>,
    /// Lists with replacement text that only content that loses something names: one the
    /// written document still holds is listed as kept.
    originals: Vec<alternates::Original>,
    /// Objects that stay and draw a form that lost content.
    holds: BTreeSet<ContentObjectId>,
}

impl Plan {
    /// Notes the object `id`, which draws `xobject`, when that is a form that lost content:
    /// the marked content around it then lost content too.
    fn note_drawn(&mut self, id: ContentObjectId, xobject: Option<u32>, layers: &Layers) {
        if xobject.is_some_and(|n| layers.lost.contains(&n)) {
            self.holds.insert(id);
        }
    }

    /// How many things it would remove.
    fn size(&self) -> usize {
        self.removal.objects.len()
            + self.removal.glyphs.len()
            + self.removal.placed.len()
            + self.removal.operators.len()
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
    /// A stream outside the pages.
    const fn of(object: u32) -> Self {
        Self {
            holder: Some(object),
            index: None,
        }
    }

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

/// Applies a page's plan: its content written again, the resources only the removed content
/// named taken out (unless a form or Type 3 font borrows the page's), the replacement text of
/// the named property lists that only stood for what went cleared in the page's copy of its
/// resources, the structure tree told which MCIDs went, and the replacement text of the
/// elements whose content went cleared. Returns the page when it changed.
fn write_page(
    doc: &mut laminapdf_model::Document,
    index: usize,
    mut plan: Plan,
    planned: page::Planned,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<Option<PageId>> {
    let page::Planned {
        mut ir,
        page,
        id,
        boxes,
    } = planned;
    let place = u32::try_from(index).ok();
    after.originals.append(&mut plan.originals);
    if plan.removal.is_empty() && plan.cleared_lists.is_empty() {
        // Nothing to write, but a form drawn here may have lost content its elements stand for.
        if !plan.touched_mcids.is_empty()
            && let Some(tags) = crate::content::PageTags::read(doc, &id)?
        {
            let elements: BTreeSet<ObjRef> = plan.touched_mcids.iter().filter_map(|&m| tags.owner(m)).collect();
            alternates::clear_elements(doc, elements, place, report, budget)?;
        }
        return Ok(None);
    }
    let tagged_before = ir.drawn_mcids();
    let refused = ir.remove_content(&plan.removal);
    finish_items(
        &mut plan,
        &refused,
        report,
        after,
        Place {
            holder: None,
            index: place,
        },
    );
    let prune = !crate::content::borrows_page_resources(doc, &page);
    let mut writer = PageContentWriter::new(doc.cos_mut().edit(), &page)?;
    writer.write_parts(&ir, &ir.encode())?;
    if !boxes.is_empty() {
        // Content that can't be closed (it ends inside a string, say) gets no boxes: the text
        // and its covers are gone all the same, and the gaps keep the fixed width.
        match writer.wrap_existing() {
            Ok(_) => {
                writer.append(&crate::redaction::relay::overlay(&boxes, None))?;
            }
            Err(e) if e.must_propagate() => return Err(e.into()),
            Err(_) => {}
        }
    }
    if prune {
        let named = ir.resource_names();
        plan.dropped.retain(|n| !named.contains(n));
        writer.remove_resources(&plan.dropped)?;
    }
    alternates::write_lists(std::mem::take(&mut plan.cleared_lists), &mut writer, &ir, place, report)?;
    drop(writer);
    let gone = crate::content::gone(&tagged_before, &ir.drawn_mcids());
    if let Some(tags) = crate::content::PageTags::read(doc, &id)? {
        // An element whose content went may stand in for it with replacement text: it goes.
        let elements: BTreeSet<ObjRef> = plan.touched_mcids.iter().filter_map(|&m| tags.owner(m)).collect();
        tags.untag(doc, &gone)?;
        alternates::clear_elements(doc, elements, place, report, budget)?;
    }
    Ok(Some(id))
}

/// Moves the plan's items into the report, but for the objects the removal refused, which are
/// kept instead.
fn finish_items(
    plan: &mut Plan,
    refused: &[(ContentObjectId, NotEditable)],
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    place: Place,
) {
    for (id, _) in refused {
        plan.items.remove(id);
        report
            .hidden_kept
            .push(KeptItem::new(KeptKind::NotRemovable, place.holder, place.index, 1));
    }
    // An item that names an object is the drawing of an `XObject`.
    after
        .removed
        .extend(plan.items.values().flatten().filter_map(|item| item.object));
    report
        .hidden_content
        .extend(std::mem::take(&mut plan.items).into_values().flatten());
    report.hidden_content.append(&mut plan.alternate);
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
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<BTreeSet<usize>> {
    type Key = (KeptKind, Option<u32>, Option<u32>);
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
                // What a pass lists about what it removed holds after the pass that removed it;
                // the rest is what the last pass still finds.
                let (carried, kept): (Vec<KeptItem>, Vec<KeptItem>) = std::mem::take(&mut plan.kept)
                    .into_iter()
                    .partition(|k| matches!(k.kind, KeptKind::AlternateTextKept | KeptKind::CoveredTextWidth));
                for item in carried {
                    let slot = alternates
                        .entry(index)
                        .or_default()
                        .entry((item.kind, item.object, item.index))
                        .or_insert_with(|| item.clone());
                    slot.count = slot.count.max(item.count);
                }
                last.insert(index, kept);
                let removing = !plan.removal.is_empty();
                if pass == 1 && !removing && planned.is_some() {
                    settled.insert(index);
                }
                if let Some(planned) = planned {
                    touched.extend(write_page(doc, index, plan, planned, report, after, budget)?);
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

/// Whether the pages hid text drawn inside some form.
fn hides_form_text(kept: &[KeptItem]) -> bool {
    kept.iter().any(|k| k.kind == KeptKind::HiddenTextInForm)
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
    let mut after = Aftermath::default();
    let streams_edited = streams::strip(doc, &mut layers, report, &mut after, budget)?;
    let first = report.hidden_kept.len();
    let mut settled = strip_pages(doc, &mut layers, report, pages, &mut after, budget)?;
    let of_pages = first..report.hidden_kept.len();
    // Annotations first: one that goes no longer draws a form, nor covers its text.
    layers::annotations(doc, &mut layers, report, pages, budget)?;
    // A form's hidden text goes where every drawing of it hides it. Only pages that hide some
    // form's text ask for the whole document to be read again.
    let forms = if hides_form_text(report.hidden_kept.get(of_pages.clone()).unwrap_or_default()) {
        form_text::strip(doc, report, &mut after, budget)?
    } else {
        form_text::Outcome::default()
    };
    let forms_edited = !forms.edited.is_empty();
    if forms_edited {
        // The pages are planned again: what stands in for a drawing of an edited form goes, and
        // they list only the form text that stayed. Replacement text an earlier pass couldn't
        // clear stays listed.
        let carried: Vec<KeptItem> = report
            .hidden_kept
            .drain(of_pages)
            .filter(|k| k.kind == KeptKind::AlternateTextKept)
            .collect();
        report.hidden_kept.extend(carried);
        streams::after_loss(doc, &mut layers, forms.edited, report, &mut after, budget)?;
        let again = report.hidden_kept.len();
        strip_pages(doc, &mut layers, report, pages, &mut after, budget)?;
        // Only the replacement text listed again is merged into what was carried: the pages'
        // other items are each their own.
        let (alternate, others): (Vec<KeptItem>, Vec<KeptItem>) = report
            .hidden_kept
            .split_off(again)
            .into_iter()
            .partition(|k| k.kind == KeptKind::AlternateTextKept);
        report.hidden_kept.extend(others);
        let listed = report.hidden_kept.len();
        report.hidden_kept.extend(alternate);
        streams::merge_kept(report, listed);
    }
    if streams_edited || forms_edited {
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
    alternates::clear_removed(doc, report, &mut after, budget)?;
    alternates::list_survivors(doc, &after.originals, report, budget)?;
    if streams_edited || forms_edited {
        settled.clear();
    }
    Ok(Check {
        config,
        off,
        kept_groups,
        settled,
        clip_inherited: layers.clip_inherited,
        kept_forms: forms.kept,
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
    layers.clip_inherited = check.clip_inherited;
    left += streams::residue(doc, &mut layers, budget)?;
    let mut unparsable = BTreeSet::new();
    let pages = page_list(doc)?;
    let mut form_text = false;
    for index in (0..pages.len()).filter(|i| !check.settled.contains(i)) {
        let plan = page::plan_page(doc, &pages, index, &mut layers, budget, &mut unparsable)?.0;
        form_text |= hides_form_text(&plan.kept);
        left += plan.size();
    }
    if form_text {
        left += form_text::residue(doc, &check.kept_forms, budget)?;
    }
    let off = doc.off_page_annotations()?;
    for (_, links) in every_annotation(doc)? {
        for link in links {
            budget.charge()?;
            left += usize::from(layers::fate(doc, &link, &off, &mut layers, budget)? == layers::Fate::Goes);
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
        clip_inherited: None,
        kept_forms: BTreeSet::new(),
    })
}
