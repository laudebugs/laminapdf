//! The content outside pages that the strip edits where it is, once for everything that draws
//! it: Form `XObject`s, tiling patterns (ISO 32000-2 §8.7.3) and Type 3 glyph procedures
//! (§9.6.4). A group's state belongs to the document, so what its layer hides goes from every
//! place that draws it. Nothing here is judged by where it lands: there is no page to measure
//! it on.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use laminapdf_content::{ContentObjectKind, ContentOps, ContentOwner, ResourceName};
use laminapdf_cos::{Dict, Name, ObjRef, Object, Stream, tolerant};
use laminapdf_model::{Kind, LaminaPdfId, Visibility};

use super::super::report::{KeptItem, KeptKind, RemovedKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::alternates::{self, Aftermath};
use super::{Layers, Place, Plan, delete, finish_items, kind_name, marked_states, page, within, xobject_state};
use crate::annot::every_annotation;
use crate::error::{Error, Result};

/// How deep [`type3_fonts`] looks into an object's own dictionaries and arrays.
const MAX_DEPTH: usize = 256;

/// What a content stream outside the pages is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Form,
    Pattern,
    /// A Type 3 glyph procedure, whose resources are its font's.
    Glyph,
}

/// One content stream outside the pages, with the resources its names resolve against: `None`
/// when they can't be told (a glyph procedure of a font without resources draws with each
/// page's, and one that two fonts share may draw with either's), so no group in it is decided.
pub(super) struct Shared {
    pub(super) object: ObjRef,
    pub(super) stream: Stream,
    pub(super) resources: Option<Rc<Dict>>,
    pub(super) role: Role,
}

/// A Type 3 font that is an object with resources of its own, and its glyph procedures.
pub(super) struct Font {
    object: ObjRef,
    resources: Rc<Dict>,
    procs: BTreeSet<u32>,
}

/// Each glyph procedure with the resources of the fonts that name it.
type Glyphs = BTreeMap<u32, Option<Rc<Dict>>>;

/// The dictionary `key` of `dict` names, read through a reference.
pub(super) fn sub_dict(doc: &laminapdf_model::Document, dict: &Dict, key: &str) -> Result<Option<Dict>> {
    Ok(match dict.get(key) {
        Some(value) => tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    })
}

/// Whether the stream dictionary is a tiling pattern's, its `/PatternType` read through a
/// reference.
fn tiling(doc: &laminapdf_model::Document, dict: &Dict) -> Result<bool> {
    let Some(value) = dict.get("PatternType") else {
        return Ok(false);
    };
    Ok(tolerant(doc.cos().deref(value))?.and_then(|o| o.as_int()) == Some(1))
}

/// Calls `found` on every Type 3 font dictionary `value` is or holds directly; references
/// aren't followed, since each object gets its own turn.
fn type3_fonts(
    doc: &laminapdf_model::Document,
    value: &Object,
    depth: usize,
    found: &mut dyn FnMut(&Dict, usize) -> Result<()>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::SanitiseLimit);
    }
    let dict = match value {
        Object::Dict(d) => d,
        Object::Stream(s) => &s.dict,
        Object::Array(items) => {
            for item in items {
                type3_fonts(doc, item, depth + 1, found)?;
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if dict.contains_key("CharProcs") && walk::name(doc, dict, "Subtype")?.as_deref() == Some(b"Type3") {
        found(dict, depth)?;
    }
    for (_, v) in dict.iter() {
        type3_fonts(doc, v, depth + 1, found)?;
    }
    Ok(())
}

/// Adds the glyph procedures of the font `dict` to `glyphs`, and returns them with the font's
/// own resources.
fn glyph_procs(
    doc: &laminapdf_model::Document,
    dict: &Dict,
    glyphs: &mut Glyphs,
    budget: &Budget,
) -> Result<(Option<Rc<Dict>>, BTreeSet<u32>)> {
    let mut numbers = BTreeSet::new();
    let Some(procs) = sub_dict(doc, dict, "CharProcs")? else {
        return Ok((None, numbers));
    };
    let resources = sub_dict(doc, dict, "Resources")?;
    budget.spend(resources.as_ref().map_or(0, Dict::len))?;
    let resources = resources.map(Rc::new);
    for (_, value) in procs.iter() {
        budget.charge()?;
        let Some(n) = walk::number(value) else { continue };
        if !numbers.insert(n) {
            continue;
        }
        match glyphs.get_mut(&n) {
            Some(known) => {
                let same = match (known.as_ref(), resources.as_ref()) {
                    (Some(a), Some(b)) if !Rc::ptr_eq(a, b) => {
                        budget.spend(a.len())?;
                        a == b
                    }
                    (a, b) => a.is_some() == b.is_some(),
                };
                if !same {
                    *known = None;
                }
            }
            None => {
                glyphs.insert(n, resources.clone());
            }
        }
    }
    Ok((resources, numbers))
}

/// Every content stream outside the pages, by object number, and the Type 3 fonts whose
/// resources may lose names: those that are objects with resources of their own. A font that is
/// a direct dictionary has its glyph procedures read too, but its resources stay as they are.
pub(super) fn collect(doc: &laminapdf_model::Document, budget: &Budget) -> Result<(Vec<Shared>, Vec<Font>)> {
    let mut out: BTreeMap<u32, Shared> = BTreeMap::new();
    let mut glyphs = Glyphs::new();
    let mut fonts = Vec::new();
    for (num, object) in walk::every_object(doc, budget)? {
        type3_fonts(doc, &object, 0, &mut |dict, depth| {
            let (resources, procs) = glyph_procs(doc, dict, &mut glyphs, budget)?;
            if depth == 0
                && let Some(resources) = resources
            {
                fonts.push(Font {
                    object: walk::object_ref(doc, num),
                    resources,
                    procs,
                });
            }
            Ok(())
        })?;
        let Object::Stream(stream) = &*object else {
            continue;
        };
        let role = if walk::name(doc, &stream.dict, "Subtype")?.as_deref() == Some(b"Form") {
            Role::Form
        } else if tiling(doc, &stream.dict)? {
            Role::Pattern
        } else {
            continue;
        };
        let resources = sub_dict(doc, &stream.dict, "Resources")?;
        budget.spend(resources.as_ref().map_or(0, Dict::len))?;
        out.insert(
            num,
            Shared {
                object: walk::object_ref(doc, num),
                stream: stream.clone(),
                resources: resources.map(Rc::new),
                role,
            },
        );
    }
    for (num, resources) in glyphs {
        if out.contains_key(&num) {
            continue;
        }
        if let Some(object) = tolerant(doc.object(num))?
            && let Object::Stream(stream) = &*object
        {
            out.insert(
                num,
                Shared {
                    object: walk::object_ref(doc, num),
                    stream: stream.clone(),
                    resources,
                    role: Role::Glyph,
                },
            );
        }
    }
    Ok((out.into_values().collect(), fonts))
}

/// What reading content past the reader's operator limit costs.
fn limit_cost(doc: &laminapdf_model::Document) -> usize {
    usize::try_from(doc.cos().limits().max_content_operators()).unwrap_or(usize::MAX)
}

/// The IR of a stream outside the pages; `None` when it can't be read, the work it cost charged.
/// A stream that is read is charged by its caller.
pub(super) fn read(
    doc: &laminapdf_model::Document,
    object: ObjRef,
    stream: &Stream,
    budget: &Budget,
) -> Result<Option<ContentOps>> {
    let Some(bytes) = tolerant(doc.cos().decode_stream(stream))? else {
        budget.charge()?;
        return Ok(None);
    };
    let owner = ContentOwner::Form(LaminaPdfId::object(Kind::Page, object));
    // Malformed content is absent; content past a hard limit (the operator limit) costs the
    // limit's work, as a page's does.
    match laminapdf_cos::absent_if_malformed(ContentOps::from_parts(
        owner,
        vec![(Some(object), bytes)],
        doc.cos().limits(),
    )) {
        Ok(Some(ir)) => Ok(Some(ir)),
        Err(e) if e.must_propagate() => Err(e.into()),
        unread => {
            if unread.is_err() {
                budget.spend(limit_cost(doc))?;
            } else {
                budget.charge()?;
            }
            Ok(None)
        }
    }
}

/// The `XObject`s `ir` draws, by object number, its names resolved against `resources`.
pub(super) fn drawn(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    budget: &Budget,
) -> Result<BTreeSet<u32>> {
    let names: BTreeSet<&Name> = ir
        .operators()
        .iter()
        .filter(|op| op.operator().keyword() == b"Do")
        .filter_map(|op| match op.operands().first() {
            Some(Object::Name(name)) => Some(name),
            _ => None,
        })
        .collect();
    if names.is_empty() {
        return Ok(BTreeSet::new());
    }
    let Some(entries) = (match resources {
        Some(resources) => sub_dict(doc, resources, "XObject")?,
        None => None,
    }) else {
        return Ok(BTreeSet::new());
    };
    budget.spend(entries.len())?;
    Ok(entries
        .iter()
        .filter(|(name, _)| names.contains(name))
        .filter_map(|(_, value)| walk::number(value))
        .collect())
}

/// The `XObject`s the Form `XObject` that is object `num` draws; none when it isn't a form.
pub(super) fn drawn_by(doc: &laminapdf_model::Document, num: u32, budget: &Budget) -> Result<BTreeSet<u32>> {
    let Some(object) = tolerant(doc.object(num))? else {
        return Ok(BTreeSet::new());
    };
    let Object::Stream(stream) = &*object else {
        return Ok(BTreeSet::new());
    };
    if walk::name(doc, &stream.dict, "Subtype")?.as_deref() != Some(b"Form") {
        return Ok(BTreeSet::new());
    }
    let Some(ir) = read(doc, walk::object_ref(doc, num), stream, budget)? else {
        return Ok(BTreeSet::new());
    };
    budget.spend(ir.operators().len())?;
    let resources = sub_dict(doc, &stream.dict, "Resources")?;
    drawn(doc, &ir, resources.as_ref(), budget)
}

/// For each operator, the text rendering mode the content itself set that is in effect before
/// it (`Tr`, saved and restored by `q` and `Q`, ISO 32000-2 §9.3.6): `None` where it is still
/// whatever the content was drawn with.
fn render_modes(ir: &ContentOps) -> Vec<Option<f64>> {
    let mut mode = None;
    let mut saved = Vec::new();
    ir.operators()
        .iter()
        .map(|op| {
            let before = mode;
            match op.operator().keyword() {
                b"q" => saved.push(mode),
                b"Q" => mode = saved.pop().unwrap_or(mode),
                b"Tr" => mode = op.operands().first().and_then(Object::as_f64).or(mode),
                _ => {}
            }
            before
        })
        .collect()
}

/// Whether a rendering mode adds the text to the clip (modes 4 to 7).
const fn clips(mode: f64) -> bool {
    mode >= 4.0
}

/// Whether the text object over `range` shows text in a clipping mode: one the content set, or,
/// where it set none and `role` inherits its caller's, one a caller may have set. A pattern
/// starts from the default state.
fn shows_clipping(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    range: std::ops::Range<usize>,
    modes: &[Option<f64>],
    role: Role,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<bool> {
    for i in range {
        let shows = ir
            .operators()
            .get(i)
            .is_some_and(|op| matches!(op.operator().keyword(), b"Tj" | b"TJ" | b"'" | b"\""));
        if !shows {
            continue;
        }
        let clipping = match modes.get(i).copied().flatten() {
            Some(mode) => clips(mode),
            None => role != Role::Pattern && layers.inherits_clip(doc, budget)?,
        };
        if clipping {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `ir` draws an `XObject` after setting a clipping mode.
fn draws_clipping_in(ir: &ContentOps, budget: &Budget) -> Result<bool> {
    budget.spend(ir.operators().len())?;
    Ok(ir
        .operators()
        .iter()
        .zip(render_modes(ir))
        .any(|(op, mode)| op.operator().keyword() == b"Do" && mode.is_some_and(clips)))
}

/// Hands each page that can be read, with its content, to `each` until it answers yes; whether
/// one did. What a page costs to read, or to fail at, is charged.
fn any_page(
    doc: &laminapdf_model::Document,
    budget: &Budget,
    each: &mut dyn FnMut(&laminapdf_model::Page<'_>, &ContentOps) -> Result<bool>,
) -> Result<bool> {
    for page in super::page_list(doc)?.iter() {
        let ir = match ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) {
            Ok(ir) => ir,
            Err(e) if e.must_propagate() => return Err(e.into()),
            Err(laminapdf_cos::Error::LimitExceeded { .. }) => {
                budget.spend(limit_cost(doc))?;
                continue;
            }
            Err(_) => {
                budget.charge()?;
                continue;
            }
        };
        if each(&page, &ir)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether any page, form, pattern or glyph procedure draws an `XObject` after setting a
/// clipping text rendering mode, so a form or glyph procedure may inherit one. Content that
/// can't be read isn't looked at.
pub(super) fn draws_clipping(doc: &laminapdf_model::Document, budget: &Budget) -> Result<bool> {
    if any_page(doc, budget, &mut |_, ir| draws_clipping_in(ir, budget))? {
        return Ok(true);
    }
    for shared in collect(doc, budget)?.0 {
        if let Some(ir) = read(doc, shared.object, &shared.stream, budget)?
            && draws_clipping_in(&ir, budget)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The appearance streams of every annotation, by object number.
pub(super) fn appearances(doc: &laminapdf_model::Document, budget: &Budget) -> Result<BTreeSet<u32>> {
    let mut out = BTreeSet::new();
    for (_, links) in every_annotation(doc)? {
        for link in links {
            budget.charge()?;
            let Some(r) = link.id.as_lamina_id().obj_ref() else {
                continue;
            };
            let Some(dict) = tolerant(doc.object(r.num))?.and_then(|o| walk::dict_of(&o).cloned()) else {
                continue;
            };
            let Some(entries) = sub_dict(doc, &dict, "AP")? else {
                continue;
            };
            for (_, value) in entries.iter() {
                budget.charge()?;
                out.extend(walk::number(value));
                // One stream, or one for each state.
                if let Some(Object::Dict(states)) = tolerant(doc.cos().deref(value))?.as_deref() {
                    budget.spend(states.len())?;
                    out.extend(states.iter().filter_map(|(_, state)| walk::number(state)));
                }
            }
        }
    }
    Ok(out)
}

/// Every `XObject` something still draws: a page, an annotation's appearance, a pattern or a
/// glyph procedure, directly or through forms.
pub(super) fn still_drawn(doc: &laminapdf_model::Document, budget: &Budget) -> Result<BTreeSet<u32>> {
    let mut roots = appearances(doc, budget)?;
    any_page(doc, budget, &mut |page, ir| {
        budget.spend(ir.operators().len())?;
        roots.extend(drawn(doc, ir, page.resources(), budget)?);
        Ok(false)
    })?;
    for shared in collect(doc, budget)?.0 {
        if shared.role != Role::Form
            && let Some(ir) = read(doc, shared.object, &shared.stream, budget)?
        {
            budget.spend(ir.operators().len())?;
            roots.extend(drawn(doc, &ir, shared.resources.as_deref(), budget)?);
        }
    }
    let mut pending: Vec<u32> = roots.iter().copied().collect();
    while let Some(num) = pending.pop() {
        budget.charge()?;
        for inner in drawn_by(doc, num, budget)? {
            if roots.insert(inner) {
                pending.push(inner);
            }
        }
    }
    Ok(roots)
}

/// Plans the removals of one stream outside the pages: what its own groups hide (its text
/// whole). With the IR for the writer; `None` when it can't be read.
fn plan(
    doc: &laminapdf_model::Document,
    shared: &Shared,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Plan, Option<ContentOps>)> {
    let mut plan = Plan::default();
    let place = Place {
        holder: Some(shared.object.num),
        index: None,
    };
    let Some(ir) = read(doc, shared.object, &shared.stream, budget)? else {
        plan.keep(KeptKind::UnreadableContent, place.holder, None, 1);
        return Ok((plan, None));
    };
    let resources = shared.resources.as_deref();
    let (op_states, seq_states) = marked_states(doc, &ir, resources, layers, budget, true)?;
    let modes = render_modes(&ir);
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
            let (own, number) = xobject_state(doc, &ir, &range, resources, layers, budget)?;
            state = within(state, own);
            xobject = number;
        }
        plan.note_drawn(id, xobject, layers);
        // Text that clips what follows stays, also by a mode set before it.
        let clipping = state == Visibility::Hidden
            && kind == ContentObjectKind::Text
            && shows_clipping(doc, &ir, range, &modes, shared.role, layers, budget)?;
        match state {
            Visibility::Hidden if clipping => {
                plan.keep(KeptKind::NotRemovable, place.holder, None, 1);
                staying.push(id);
            }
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
    let held = crate::content::object_owners(&ir);
    page::strays(&mut plan, &ir, &op_states, &held);
    page::sweep(&mut plan, &ir, &seq_states, &staying, &held, &BTreeMap::new(), place);
    alternates::named_lists(doc, &ir, resources, &mut plan, place, false)?;
    Ok((plan, Some(ir)))
}

/// `resources` without the entries `dropped` names.
fn without(doc: &laminapdf_model::Document, resources: &Dict, dropped: &BTreeSet<ResourceName>) -> Result<Dict> {
    let mut categories: BTreeMap<&'static str, BTreeSet<&Name>> = BTreeMap::new();
    for name in dropped {
        categories.entry(name.category).or_default().insert(&name.name);
    }
    let mut resources = resources.clone();
    for (category, names) in categories {
        let Some(old) = sub_dict(doc, &resources, category)? else {
            continue;
        };
        let entries: Dict = old
            .iter()
            .filter(|(k, _)| !names.contains(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        resources.insert(category, Object::Dict(entries));
    }
    Ok(resources)
}

/// Applies a plan: the stream written again in place, with the resource names the removed
/// content alone used taken out of a copy of a form's or pattern's resources, unless a form or
/// Type 3 font they name borrows them; and, for a form, the replacement text of the structure
/// elements whose content went cleared. Returns the names a rewritten stream no longer uses
/// (a glyph procedure's are its font's to drop); `None` when it wasn't rewritten.
pub(super) fn write(
    doc: &mut laminapdf_model::Document,
    shared: &Shared,
    mut plan: Plan,
    mut ir: ContentOps,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<Option<BTreeSet<ResourceName>>> {
    report.hidden_kept.append(&mut plan.kept);
    after.originals.append(&mut plan.originals);
    let rewrite = !plan.removal.is_empty();
    if rewrite {
        let refused = ir.remove_content(&plan.removal);
        finish_items(&mut plan, &refused, report, after, Place::of(shared.object.num));
        let bytes: Vec<u8> = ir
            .encode_every_part()
            .parts
            .iter()
            .filter_map(|p| p.bytes())
            .flat_map(<[u8]>::to_vec)
            .collect();
        let mut dict = shared.stream.dict.clone();
        for key in ["Filter", "DecodeParms", "Length", "DL"] {
            dict.remove(key);
        }
        let named = ir.resource_names();
        plan.dropped.retain(|n| !named.contains(n));
        if shared.role != Role::Glyph
            && !plan.dropped.is_empty()
            && let Some(resources) = &shared.resources
            && !crate::content::borrows_resources(doc, resources)
        {
            let pruned = without(doc, resources, &plan.dropped)?;
            dict.insert("Resources", Object::Dict(pruned));
        }
        doc.cos_mut()
            .edit()
            .set(shared.object, Object::Stream(Stream::flate(dict, &bytes)))?;
    }
    if shared.role == Role::Form && (rewrite || !plan.touched_mcids.is_empty()) {
        let touched = Some(&plan.touched_mcids);
        alternates::clear_xobject(
            doc,
            shared.object.num,
            &shared.stream.dict,
            touched,
            report,
            after,
            budget,
        )?;
    }
    Ok(rewrite.then_some(plan.dropped))
}

/// Takes out of each Type 3 font's resources the names its edited glyph procedures dropped and
/// none of its procedures still uses. Each procedure is read once, however many fonts name it.
fn prune_fonts(
    doc: &mut laminapdf_model::Document,
    fonts: &[Font],
    dropped: &BTreeMap<u32, BTreeSet<ResourceName>>,
    budget: &Budget,
) -> Result<()> {
    // What each procedure still names; `None` for one that can't be read.
    let mut uses: BTreeMap<u32, Option<Rc<BTreeSet<ResourceName>>>> = BTreeMap::new();
    for font in fonts {
        let mut gone = BTreeSet::new();
        for names in font.procs.iter().filter_map(|n| dropped.get(n)) {
            budget.spend(names.len())?;
            gone.extend(names.iter().cloned());
        }
        if gone.is_empty() || crate::content::borrows_resources(doc, &font.resources) {
            continue;
        }
        for &num in &font.procs {
            budget.charge()?;
            let named = if let Some(known) = uses.get(&num) {
                known.clone()
            } else {
                let named = match tolerant(doc.object(num))?.as_deref() {
                    Some(Object::Stream(stream)) => match read(doc, walk::object_ref(doc, num), stream, budget)? {
                        Some(ir) => {
                            budget.spend(ir.operators().len())?;
                            Some(Rc::new(ir.resource_names()))
                        }
                        None => None,
                    },
                    _ => Some(Rc::default()),
                };
                uses.insert(num, named.clone());
                named
            };
            // A procedure that can't be read may use any of them.
            let Some(named) = named else {
                gone.clear();
                break;
            };
            budget.spend(gone.len())?;
            gone.retain(|n| !named.contains(n));
        }
        if gone.is_empty() {
            continue;
        }
        let pruned = without(doc, &font.resources, &gone)?;
        crate::pages::edit_dict(doc, font.object, |d| {
            d.insert("Resources", Object::Dict(pruned));
        })?;
    }
    Ok(())
}

/// Whether `ir`, whose names can't be resolved, draws something and has marked content that may
/// stand in for it.
fn draws_blind(ir: &ContentOps) -> bool {
    ir.operators().iter().any(|op| op.operator().keyword() == b"Do")
        && ir.marked().iter().any(|seq| {
            seq.mcid.is_some()
                || match ir
                    .operators()
                    .get(seq.begin)
                    .map(laminapdf_content::ContentOp::operands)
                {
                    Some([_, Object::Dict(list), ..]) => alternates::replacement_text(list),
                    Some([Object::Name(tag), Object::Name(_), ..]) => tag.as_bytes() != b"OC",
                    _ => false,
                }
        })
}

/// Merges the kept items from `first` on into those before them, one for each kind, object and
/// page, at the larger count.
pub(super) fn merge_kept(report: &mut SanitiseReport, first: usize) {
    let later: Vec<KeptItem> = report.hidden_kept.split_off(first);
    let mut at: BTreeMap<(KeptKind, Option<u32>, Option<u32>), usize> = report
        .hidden_kept
        .iter()
        .enumerate()
        .map(|(i, k)| ((k.kind, k.object, k.index), i))
        .collect();
    for item in later {
        let key = (item.kind, item.object, item.index);
        if let Some(known) = at.get(&key).and_then(|&i| report.hidden_kept.get_mut(i)) {
            known.count = known.count.max(item.count);
        } else {
            at.insert(key, report.hidden_kept.len());
            report.hidden_kept.push(item);
        }
    }
}

/// `changed` and every form that draws one of them, however deeply.
fn with_callers(
    changed: BTreeSet<u32>,
    draws: &BTreeMap<u32, BTreeSet<u32>>,
    budget: &Budget,
) -> Result<BTreeSet<u32>> {
    let mut callers: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (&form, drawn) in draws {
        for &inner in drawn {
            budget.charge()?;
            callers.entry(inner).or_default().push(form);
        }
    }
    let mut all = changed;
    let mut pending: Vec<u32> = all.iter().copied().collect();
    while let Some(num) = pending.pop() {
        for &caller in callers.get(&num).into_iter().flatten() {
            budget.charge()?;
            if all.insert(caller) {
                pending.push(caller);
            }
        }
    }
    Ok(all)
}

/// Plans and writes every stream outside the pages, then once more each one that draws a form
/// that lost content, so that what stands in for it there goes too; [`Layers::lost`] is left
/// naming every form that lost content, for the pages. Whether any stream changed.
pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<bool> {
    let (streams, fonts) = collect(doc, budget)?;
    let mut changed = BTreeSet::new();
    let mut draws: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut glyphs: BTreeMap<u32, BTreeSet<ResourceName>> = BTreeMap::new();
    let mut blind = Vec::new();
    for shared in streams {
        let (planned, ir) = plan(doc, &shared, layers, budget)?;
        let Some(ir) = ir else {
            report.hidden_kept.extend(planned.kept);
            continue;
        };
        if shared.resources.is_none() && draws_blind(&ir) {
            blind.push(shared.object.num);
        }
        draws.insert(shared.object.num, drawn(doc, &ir, shared.resources.as_deref(), budget)?);
        if let Some(dropped) = write(doc, &shared, planned, ir, report, after, budget)? {
            changed.insert(shared.object.num);
            if shared.role == Role::Glyph {
                glyphs.insert(shared.object.num, dropped);
            }
        }
    }
    prune_fonts(doc, &fonts, &glyphs, budget)?;
    let edited = !changed.is_empty();
    layers.lost = with_callers(changed, &draws, budget)?;
    let first = report.hidden_kept.len();
    // What a stream whose names can't be resolved draws may be one of them.
    if !layers.lost.is_empty() {
        report.hidden_kept.extend(
            blind
                .into_iter()
                .map(|n| KeptItem::new(KeptKind::AlternateTextKept, Some(n), None, 1)),
        );
    }
    let lost = layers.lost.clone();
    reclear(doc, layers, &draws, &lost, report, after, budget)?;
    merge_kept(report, first);
    Ok(edited)
}

/// Plans and writes once more each stream that, by `draws`, draws one of `lost`, so that what
/// stands in for it there goes too.
fn reclear(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    draws: &BTreeMap<u32, BTreeSet<u32>>,
    lost: &BTreeSet<u32>,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<()> {
    let callers: BTreeSet<u32> = draws
        .iter()
        .filter(|(_, drawn)| drawn.iter().any(|n| lost.contains(n)))
        .map(|(&form, _)| form)
        .collect();
    if callers.is_empty() {
        return Ok(());
    }
    for shared in collect(doc, budget)?.0 {
        if !callers.contains(&shared.object.num) {
            continue;
        }
        let (mut planned, ir) = plan(doc, &shared, layers, budget)?;
        // The first pass listed what this stream keeps.
        planned.kept.retain(|k| k.kind == KeptKind::AlternateTextKept);
        if let Some(ir) = ir {
            write(doc, &shared, planned, ir, report, after, budget)?;
        }
    }
    Ok(())
}

/// Notes that the forms `lost` lost content after [`strip`] ran: they and every form that
/// draws one join [`Layers::lost`], and what stands in for them in the streams outside the
/// pages goes.
pub(super) fn after_loss(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    lost: BTreeSet<u32>,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<()> {
    let mut draws = BTreeMap::new();
    for shared in collect(doc, budget)?.0 {
        if let Some(ir) = read(doc, shared.object, &shared.stream, budget)? {
            budget.spend(ir.operators().len())?;
            draws.insert(shared.object.num, drawn(doc, &ir, shared.resources.as_deref(), budget)?);
        }
    }
    let all = with_callers(lost, &draws, budget)?;
    layers.lost.extend(all.iter().copied());
    let first = report.hidden_kept.len();
    reclear(doc, layers, &draws, &all, report, after, budget)?;
    merge_kept(report, first);
    Ok(())
}

/// How many removals the plans of the streams outside the pages would still make.
pub(super) fn residue(doc: &laminapdf_model::Document, layers: &mut Layers, budget: &Budget) -> Result<usize> {
    let mut left = 0;
    for shared in collect(doc, budget)?.0 {
        left += plan(doc, &shared, layers, budget)?.0.size();
    }
    Ok(left)
}
