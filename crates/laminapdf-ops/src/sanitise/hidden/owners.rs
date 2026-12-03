//! The content outside pages that the strip edits where it is, once for everything that draws
//! it: Form `XObject`s, tiling patterns (ISO 32000-2 §8.7.3) and Type 3 glyph procedures
//! (§9.6.4). A group's state belongs to the document, so what its layer hides goes from every
//! place that draws it. Nothing here is judged by where it lands: there is no page to measure
//! it on.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, ContentOwner, ResourceName};
use laminapdf_cos::{Dict, ObjRef, Object, Stream, tolerant};
use laminapdf_model::{Kind, LaminaPdfId, Visibility};

use super::super::report::{KeptKind, RemovedKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::{
    Layers, Place, Plan, alternates, delete, finish_items, kind_name, marked_states, page, within, xobject_state,
};
use crate::error::Result;

/// What a content stream outside the pages is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Form,
    Pattern,
    /// A Type 3 glyph procedure, whose resources are its font's.
    Glyph,
}

/// One content stream outside the pages, with the resources its names resolve against: `None`
/// when they can't be told (a glyph procedure of a font without resources draws with each
/// page's, and one that two fonts share may draw with either's), so no group in it is decided.
struct Owner {
    object: ObjRef,
    stream: Stream,
    resources: Option<Dict>,
    role: Role,
}

/// A Type 3 font with resources of its own, and its glyph procedures.
struct Font {
    object: ObjRef,
    resources: Dict,
    procs: Vec<u32>,
}

/// The dictionary `key` of `dict` names, read through a reference.
fn sub_dict(doc: &laminapdf_model::Document, dict: &Dict, key: &str) -> Result<Option<Dict>> {
    Ok(match dict.get(key) {
        Some(value) => tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    })
}

/// Every content stream outside the pages, by object number, and the Type 3 fonts with
/// resources of their own. A font that is a direct dictionary isn't found: its glyph
/// procedures stay as they are, and so does a group they name.
fn collect(doc: &laminapdf_model::Document, budget: &Budget) -> Result<(Vec<Owner>, Vec<Font>)> {
    let mut out: BTreeMap<u32, Owner> = BTreeMap::new();
    // Each glyph procedure with the resources of the fonts that name it.
    let mut glyphs: BTreeMap<u32, Option<Dict>> = BTreeMap::new();
    let mut fonts = Vec::new();
    for (num, object) in walk::every_object(doc, budget)? {
        let Some(dict) = walk::dict_of(&object) else {
            continue;
        };
        let subtype = walk::name(doc, dict, "Subtype")?;
        if let Object::Stream(stream) = &*object {
            let role = if subtype.as_deref() == Some(b"Form") {
                Role::Form
            } else if dict.get_int("PatternType") == Some(1) {
                Role::Pattern
            } else {
                continue;
            };
            out.insert(
                num,
                Owner {
                    object: walk::object_ref(doc, num),
                    stream: stream.clone(),
                    resources: sub_dict(doc, dict, "Resources")?,
                    role,
                },
            );
        } else if subtype.as_deref() == Some(b"Type3") {
            let Some(procs) = sub_dict(doc, dict, "CharProcs")? else {
                continue;
            };
            let resources = sub_dict(doc, dict, "Resources")?;
            let mut numbers = Vec::new();
            for (_, value) in procs.iter() {
                budget.charge()?;
                let Some(n) = walk::number(value) else { continue };
                numbers.push(n);
                glyphs
                    .entry(n)
                    .and_modify(|known| {
                        if *known != resources {
                            *known = None;
                        }
                    })
                    .or_insert_with(|| resources.clone());
            }
            if let Some(resources) = resources {
                fonts.push(Font {
                    object: walk::object_ref(doc, num),
                    resources,
                    procs: numbers,
                });
            }
        }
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
                Owner {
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

/// The IR of a stream outside the pages; `None` when it can't be read, the work it cost charged.
fn read(
    doc: &laminapdf_model::Document,
    object: ObjRef,
    stream: &Stream,
    budget: &Budget,
) -> Result<Option<ContentOps>> {
    let Some(bytes) = tolerant(doc.cos().decode_stream(stream))? else {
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
                budget.spend(usize::try_from(doc.cos().limits().max_content_operators()).unwrap_or(usize::MAX))?;
            } else {
                budget.charge()?;
            }
            Ok(None)
        }
    }
}

/// For each operator, the text rendering mode the content itself set that is in effect before
/// it (`Tr`, saved and restored by `q` and `Q`, ISO 32000-2 §9.3.6): `None` where it is still
/// whatever the content was drawn with.
fn render_modes(ir: &ContentOps) -> Vec<Option<i64>> {
    let mut mode = None;
    let mut saved = Vec::new();
    ir.operators()
        .iter()
        .map(|op| {
            let before = mode;
            match op.operator().keyword() {
                b"q" => saved.push(mode),
                b"Q" => mode = saved.pop().unwrap_or(mode),
                b"Tr" => mode = op.operands().first().and_then(Object::as_int).or(mode),
                _ => {}
            }
            before
        })
        .collect()
}

/// Whether a rendering mode adds the text to the clip (modes 4 to 7).
const fn clips(mode: i64) -> bool {
    mode >= 4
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

/// Whether any page, form, pattern or glyph procedure draws an `XObject` after setting a
/// clipping text rendering mode, so a form or glyph procedure may inherit one. Content that
/// can't be read isn't looked at.
pub(super) fn draws_clipping(doc: &laminapdf_model::Document, budget: &Budget) -> Result<bool> {
    for page in super::page_list(doc)?.iter() {
        let ir = match ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) {
            Ok(ir) => ir,
            Err(e) if e.must_propagate() => return Err(e.into()),
            Err(_) => {
                budget.charge()?;
                continue;
            }
        };
        if draws_clipping_in(&ir, budget)? {
            return Ok(true);
        }
    }
    for owner in collect(doc, budget)?.0 {
        if let Some(ir) = read(doc, owner.object, &owner.stream, budget)?
            && draws_clipping_in(&ir, budget)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Plans the removals of one stream outside the pages: what its own groups hide (its text
/// whole). With the IR for the writer; `None` when it can't be read.
fn plan(
    doc: &laminapdf_model::Document,
    owner: &Owner,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<(Plan, Option<ContentOps>)> {
    let mut plan = Plan::default();
    let place = Place {
        holder: Some(owner.object.num),
        index: None,
    };
    let Some(ir) = read(doc, owner.object, &owner.stream, budget)? else {
        plan.keep(KeptKind::UnreadableContent, place.holder, None, 1);
        return Ok((plan, None));
    };
    let resources = owner.resources.as_ref();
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
        // Text that clips what follows stays, also by a mode set before it. A pattern starts
        // from the default state; a form or glyph procedure inherits its caller's.
        let clipping = state == Visibility::Hidden
            && kind == ContentObjectKind::Text
            && match modes.get(range.start).copied().flatten() {
                Some(mode) => clips(mode),
                None => owner.role != Role::Pattern && layers.inherits_clip(doc, budget)?,
            };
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
    let held = page::owners(&ir);
    page::strays(&mut plan, &ir, &op_states, &held);
    page::sweep(&mut plan, &ir, &seq_states, &staying, &held, &BTreeMap::new(), place);
    alternates::named_lists(doc, &ir, resources, &mut plan, place, false)?;
    Ok((plan, Some(ir)))
}

/// `resources` without the entries `dropped` names.
fn without(doc: &laminapdf_model::Document, resources: &Dict, dropped: &BTreeSet<ResourceName>) -> Result<Dict> {
    let mut resources = resources.clone();
    for category in dropped.iter().map(|n| n.category).collect::<BTreeSet<_>>() {
        let Some(old) = sub_dict(doc, &resources, category)? else {
            continue;
        };
        let entries: Dict = old
            .iter()
            .filter(|(k, _)| !dropped.iter().any(|n| n.category == category && n.name == **k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        resources.insert(category, Object::Dict(entries));
    }
    Ok(resources)
}

/// Applies a plan: the stream written again in place, with the resource names the removed
/// content alone used taken out of a copy of a form's or pattern's resources, unless a form or
/// Type 3 font they name borrows them; then, for a form, the replacement text of the structure
/// elements whose content went cleared. Returns the names a changed stream no longer uses
/// (a glyph procedure's are its font's to drop); `None` when nothing changed.
fn write(
    doc: &mut laminapdf_model::Document,
    owner: &Owner,
    mut plan: Plan,
    mut ir: ContentOps,
    report: &mut SanitiseReport,
    originals: &mut Vec<alternates::Original>,
    budget: &Budget,
) -> Result<Option<BTreeSet<ResourceName>>> {
    report.hidden_kept.append(&mut plan.kept);
    if plan.removal.is_empty() {
        return Ok(None);
    }
    originals.append(&mut plan.originals);
    let refused = ir.remove_content(&plan.removal);
    finish_items(&mut plan, &refused, report, Some(owner.object.num), None);
    let bytes: Vec<u8> = ir
        .encode_every_part()
        .parts
        .iter()
        .filter_map(|p| p.bytes())
        .flat_map(<[u8]>::to_vec)
        .collect();
    let mut dict = owner.stream.dict.clone();
    for key in ["Filter", "DecodeParms", "Length", "DL"] {
        dict.remove(key);
    }
    let named = ir.resource_names();
    plan.dropped.retain(|n| !named.contains(n));
    if owner.role != Role::Glyph
        && !plan.dropped.is_empty()
        && let Some(resources) = &owner.resources
        && !crate::content::borrows_resources(doc, resources)
    {
        let pruned = without(doc, resources, &plan.dropped)?;
        dict.insert("Resources", Object::Dict(pruned));
    }
    doc.cos_mut()
        .edit()
        .set(owner.object, Object::Stream(Stream::flate(dict, &bytes)))?;
    if owner.role == Role::Form {
        alternates::clear_form(
            doc,
            owner.object,
            &owner.stream.dict,
            &plan.touched_mcids,
            report,
            budget,
        )?;
    }
    Ok(Some(plan.dropped))
}

/// Takes out of a Type 3 font's resources the names its edited glyph procedures dropped and
/// none of its procedures still uses.
fn prune_font(
    doc: &mut laminapdf_model::Document,
    font: &Font,
    dropped: &BTreeMap<u32, BTreeSet<ResourceName>>,
    budget: &Budget,
) -> Result<()> {
    let mut gone: BTreeSet<ResourceName> = font
        .procs
        .iter()
        .filter_map(|n| dropped.get(n))
        .flatten()
        .cloned()
        .collect();
    if gone.is_empty() || crate::content::borrows_resources(doc, &font.resources) {
        return Ok(());
    }
    for &num in &font.procs {
        budget.charge()?;
        let Some(object) = tolerant(doc.object(num))? else {
            continue;
        };
        let Object::Stream(stream) = &*object else { continue };
        // A procedure that can't be read may use any of them.
        let Some(ir) = read(doc, walk::object_ref(doc, num), stream, budget)? else {
            return Ok(());
        };
        let named = ir.resource_names();
        gone.retain(|n| !named.contains(n));
    }
    if gone.is_empty() {
        return Ok(());
    }
    let pruned = without(doc, &font.resources, &gone)?;
    crate::pages::edit_dict(doc, font.object, |d| {
        d.insert("Resources", Object::Dict(pruned));
    })
}

/// Plans and writes every stream outside the pages. Whether any changed.
pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    report: &mut SanitiseReport,
    originals: &mut Vec<alternates::Original>,
    budget: &Budget,
) -> Result<bool> {
    let (owners, fonts) = collect(doc, budget)?;
    let mut changed = false;
    let mut glyphs: BTreeMap<u32, BTreeSet<ResourceName>> = BTreeMap::new();
    for owner in owners {
        let (planned, ir) = plan(doc, &owner, layers, budget)?;
        let Some(ir) = ir else {
            report.hidden_kept.extend(planned.kept);
            continue;
        };
        if let Some(dropped) = write(doc, &owner, planned, ir, report, originals, budget)? {
            changed = true;
            if owner.role == Role::Glyph {
                glyphs.insert(owner.object.num, dropped);
            }
        }
    }
    for font in &fonts {
        prune_font(doc, font, &glyphs, budget)?;
    }
    Ok(changed)
}

/// How many removals the plans of the streams outside the pages would still make.
pub(super) fn residue(doc: &laminapdf_model::Document, layers: &mut Layers, budget: &Budget) -> Result<usize> {
    let mut left = 0;
    for owner in collect(doc, budget)?.0 {
        left += plan(doc, &owner, layers, budget)?.0.size();
    }
    Ok(left)
}
