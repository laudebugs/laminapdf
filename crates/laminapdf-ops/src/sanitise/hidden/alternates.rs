//! Replacement text (`/ActualText`, `/Alt`, `/E`, ISO 32000-2 §14.9) that could stand in for
//! content that went, outside the content streams themselves: on structure elements, of a
//! page's marked content or an `XObject`'s (§14.7.5.4), and in the property lists a marked
//! sequence names in the resources (§14.6.2).

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentOps, PageContentWriter, ResourceName};
use laminapdf_cos::{Dict, Name, ObjRef, Object, tolerant};

use super::super::report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::{Place, Plan, streams};
use crate::error::Result;

/// The keys that hold replacement text.
const KEYS: [&str; 3] = ["ActualText", "Alt", "E"];

/// How many levels up the structure tree [`clear_elements`] climbs from one element.
const MAX_ANCESTORS: usize = 64;

/// Whether a property list or structure element holds replacement text that could carry the
/// content it stands for.
pub(super) fn replacement_text(dict: &Dict) -> bool {
    KEYS.iter().any(|k| dict.contains_key(k))
}

/// What the edits of the content leave to do or to look at once they are written.
#[derive(Debug, Default)]
pub(super) struct Aftermath {
    /// Lists with replacement text that only content that loses something names: one the
    /// written document still holds is listed as kept.
    pub(super) originals: Vec<Original>,
    /// The `XObject`s whose drawing went.
    pub(super) removed: BTreeSet<u32>,
    /// The structure tree's parent tree, read once.
    parents: Option<BTreeMap<i64, Object>>,
}

/// A page's `/Properties` entry to write again without its replacement text.
#[derive(Debug)]
pub(super) struct Cleared {
    name: Name,
    /// The list without its replacement text.
    list: Dict,
    /// The list's own object, when the entry referred to one.
    object: Option<u32>,
}

/// Writes `lists` into the page's copy of its resources, those the content written still names
/// (one it no longer names went with the resources only the removed content used).
pub(super) fn write_lists(
    lists: Vec<Cleared>,
    writer: &mut PageContentWriter<'_>,
    ir: &ContentOps,
    place: Option<u32>,
    report: &mut SanitiseReport,
) -> Result<()> {
    if lists.is_empty() {
        return Ok(());
    }
    let named = ir.resource_names();
    let mut entries = Vec::new();
    for cleared in lists {
        let name = ResourceName::new("Properties", cleared.name);
        if named.contains(&name) {
            entries.push((name, Object::Dict(cleared.list)));
            report.hidden_content.push(
                Removed::new(RemovedKind::AlternateText, cleared.object)
                    .at(place)
                    .of_subtype(Some("marked-content".to_owned())),
            );
        }
    }
    writer.set_resources(entries)?;
    Ok(())
}

/// A property list with replacement text as the resources held it before the strip.
#[derive(Debug)]
pub(super) struct Original {
    object: Option<u32>,
    list: Dict,
    place: Place,
}

/// Decides what happens to the named property lists of the sequences `plan` takes content from.
/// When only those sequences name a list, a `clearable` owner (a page whose resources nothing
/// borrows) writes it again without its replacement text, and either way the list as it was is
/// looked for again once everything is written. A list that other content names too, or one on
/// a sequence that stays in an owner that isn't clearable, stays and is listed.
pub(super) fn named_lists(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    plan: &mut Plan,
    place: Place,
    clearable: bool,
) -> Result<()> {
    if plan.lists.is_empty() {
        return Ok(());
    }
    // Every use of one of those names that isn't one of the sequences losing content: another
    // `BDC`, or a marked point (`DP`) that stays.
    let sequences: BTreeMap<usize, usize> = ir.marked().iter().enumerate().map(|(i, m)| (m.begin, i)).collect();
    let mut shared: BTreeSet<Name> = BTreeSet::new();
    for (i, op) in ir.operators().iter().enumerate() {
        if !matches!(op.operator().keyword(), b"BDC" | b"DP") {
            continue;
        }
        let [_, Object::Name(name), ..] = op.operands() else {
            continue;
        };
        let Some(losing) = plan.lists.get(name) else { continue };
        // The sweep lists the sequences in ascending order.
        let loses =
            sequences.get(&i).is_some_and(|s| losing.binary_search(s).is_ok()) || plan.removal.operators.contains(&i);
        if !loses {
            shared.insert(name.clone());
        }
    }
    let lists = std::mem::take(&mut plan.lists);
    let Some(properties) = (match resources.and_then(|r| r.get("Properties")) {
        Some(value) => tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    }) else {
        return Ok(());
    };
    // Read once into a map: a page may name as many lists as it has sequences.
    let properties: BTreeMap<&Name, &Object> = properties.iter().collect();
    for (name, losing) in lists {
        let Some(&value) = properties.get(&name) else {
            continue;
        };
        let Some(list) = tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()) else {
            continue;
        };
        if !replacement_text(&list) {
            continue;
        }
        let object = walk::number(value);
        let staying = losing.iter().filter(|s| !plan.removal.sequences.contains(s)).count();
        if shared.contains(&name) || (!clearable && staying > 0) {
            plan.keep(KeptKind::AlternateTextKept, place.holder, place.index, losing.len());
            continue;
        }
        if clearable {
            let mut cleared = list.clone();
            for key in KEYS {
                cleared.remove(key);
            }
            plan.cleared_lists.push(Cleared {
                name,
                list: cleared,
                object,
            });
        }
        plan.originals.push(Original { object, list, place });
    }
    Ok(())
}

/// Lists as kept each of `originals` that what the save writes still holds: resources other
/// content shares (a page tree node's, say) keep the list as it was.
pub(super) fn list_survivors(
    doc: &laminapdf_model::Document,
    originals: &[Original],
    report: &mut SanitiseReport,
    budget: &Budget,
) -> Result<()> {
    if originals.is_empty() {
        return Ok(());
    }
    let reached = walk::reachable(doc, budget, None)?;
    // A list that was a direct dictionary is found again by what it holds, as it is written.
    let written = |list: &Dict| Object::Dict(list.clone()).to_bytes();
    let mut direct: BTreeMap<Vec<u8>, bool> = originals
        .iter()
        .filter(|o| o.object.is_none())
        .map(|o| (written(&o.list), false))
        .collect();
    if !direct.is_empty() {
        for &num in &reached {
            let Some(object) = tolerant(doc.object(num))? else {
                continue;
            };
            let mut copy = (*object).clone();
            walk::each_dict(&mut copy, budget, &mut |dict| {
                if replacement_text(dict)
                    && let Some(found) = direct.get_mut(&written(dict))
                {
                    *found = true;
                }
                Ok(false)
            })?;
        }
    }
    let mut listed = BTreeSet::new();
    for original in originals {
        budget.charge()?;
        let survives = match original.object {
            Some(num) => reached.contains(&num),
            None => direct.get(&written(&original.list)).copied().unwrap_or(false),
        };
        let holder = original.object.or(original.place.holder);
        if survives && listed.insert((holder, original.place.index)) {
            report.hidden_kept.push(KeptItem::new(
                KeptKind::AlternateTextKept,
                holder,
                original.place.index,
                1,
            ));
        }
    }
    Ok(())
}

/// The parent tree's entries (§14.7.5.4), read the first time they are asked for.
fn parents<'a>(
    doc: &laminapdf_model::Document,
    after: &'a mut Aftermath,
    budget: &Budget,
) -> Result<&'a BTreeMap<i64, Object>> {
    if after.parents.is_none() {
        let root = doc.catalog()?.get("StructTreeRoot").cloned();
        let tree = match root {
            Some(root) => {
                tolerant(doc.cos().deref(&root))?.and_then(|r| r.as_dict().and_then(|d| d.get("ParentTree").cloned()))
            }
            None => None,
        };
        let entries = match tree {
            Some(tree) => tolerant(doc.number_tree(tree).entries())?.unwrap_or_default(),
            None => Vec::new(),
        };
        budget.spend(entries.len())?;
        after.parents = Some(entries.into_iter().collect());
    }
    Ok(after.parents.get_or_insert_default())
}

/// Clears the replacement text of the structure elements that own what the `XObject` that is
/// object `num`, with dictionary `dict`, lost: the elements its `/StructParents` entry names
/// for the MCIDs `touched` (every one it names when `touched` is `None`, since the whole of it
/// went), or the one its `/StructParent` names, and every element above them. What the parent
/// tree can't name is listed as kept.
pub(super) fn clear_xobject(
    doc: &mut laminapdf_model::Document,
    num: u32,
    dict: &Dict,
    touched: Option<&BTreeSet<i64>>,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<()> {
    let mut elements = BTreeSet::new();
    let mut unknown = 0;
    if let Some(key) = dict.get_int("StructParents")
        && touched.is_none_or(|t| !t.is_empty())
    {
        budget.charge()?;
        let entry = parents(doc, after, budget)?.get(&key).cloned();
        let value = match &entry {
            Some(entry) => tolerant(doc.cos().deref(entry))?,
            None => None,
        };
        match (value.as_deref().and_then(Object::as_array), touched) {
            (Some(slots), None) => {
                budget.spend(slots.len())?;
                elements.extend(slots.iter().filter_map(Object::as_ref));
            }
            (Some(slots), Some(touched)) => {
                for &mcid in touched {
                    budget.charge()?;
                    let slot = usize::try_from(mcid).ok().and_then(|i| slots.get(i));
                    match slot.and_then(Object::as_ref) {
                        Some(element) => {
                            elements.insert(element);
                        }
                        None => unknown += 1,
                    }
                }
            }
            (None, touched) => unknown += touched.map_or(1, BTreeSet::len),
        }
    }
    if let Some(key) = dict.get_int("StructParent") {
        budget.charge()?;
        match parents(doc, after, budget)?.get(&key).and_then(Object::as_ref) {
            Some(element) => {
                elements.insert(element);
            }
            None => unknown += 1,
        }
    }
    if unknown > 0 {
        report
            .hidden_kept
            .push(KeptItem::new(KeptKind::AlternateTextKept, Some(num), None, unknown));
    }
    clear_elements(doc, elements, None, report, budget)
}

/// Clears the replacement text of the structure elements of every `XObject` whose drawing went,
/// and of those the forms among them draw. One that something still draws keeps it, since it
/// stands for what shows there, and is listed as kept.
pub(super) fn clear_removed(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<u32> = std::mem::take(&mut after.removed).into_iter().collect();
    let mut tagged = Vec::new();
    while let Some(num) = pending.pop() {
        budget.charge()?;
        if !seen.insert(num) {
            continue;
        }
        let Some(dict) = tolerant(doc.object(num))?.and_then(|o| walk::dict_of(&o).cloned()) else {
            continue;
        };
        if dict.contains_key("StructParents") || dict.contains_key("StructParent") {
            tagged.push((num, dict));
        }
        pending.extend(streams::drawn_by(doc, num, budget)?);
    }
    // The whole document is read for what is still drawn, so only when it matters.
    if tagged.is_empty() {
        return Ok(());
    }
    let drawn = streams::still_drawn(doc, budget)?;
    for (num, dict) in tagged {
        if drawn.contains(&num) {
            report
                .hidden_kept
                .push(KeptItem::new(KeptKind::AlternateTextKept, Some(num), None, 1));
        } else {
            clear_xobject(doc, num, &dict, None, report, after, budget)?;
        }
    }
    Ok(())
}

/// Clears the replacement text of `elements` and of every element above them, up to the
/// structure tree root: any of them could stand in for content that went. Each element is read
/// once; a parent chain longer than [`MAX_ANCESTORS`] stops there, and is listed as kept.
pub(super) fn clear_elements(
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
            if !seen.insert(current.num) {
                break;
            }
            if depth > MAX_ANCESTORS {
                report
                    .hidden_kept
                    .push(KeptItem::new(KeptKind::AlternateTextKept, Some(current.num), place, 1));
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
            if replacement_text(&dict) {
                crate::pages::edit_dict(doc, current, |d| {
                    for key in KEYS {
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
