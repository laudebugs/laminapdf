//! Replacement text (`/ActualText`, `/Alt`, `/E`, ISO 32000-2 §14.9) that could stand in for
//! content that went, outside the content streams themselves: on structure elements, of a
//! page's marked content or a Form `XObject`'s (§14.7.5.4), and in the property lists a marked
//! sequence names in the resources (§14.6.2).

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentOps, PageContentWriter, ResourceName};
use laminapdf_cos::{Dict, Name, ObjRef, Object, tolerant};

use super::super::report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::{Place, Plan, entry, page};
use crate::error::Result;

/// The keys that hold replacement text.
const KEYS: [&str; 3] = ["ActualText", "Alt", "E"];

/// How many levels up the structure tree [`clear_elements`] climbs from one element.
const MAX_ANCESTORS: usize = 64;

/// A page's `/Properties` entry to write again without its replacement text.
#[derive(Debug)]
pub(super) struct Cleared {
    name: Name,
    /// The list without its replacement text.
    list: Dict,
    /// The list's own object, when the entry referred to one.
    object: Option<u32>,
}

impl Cleared {
    /// Writes the entry into the page's copy of its resources, when the content written still
    /// names it (one it no longer names went with the resources only the removed content used).
    pub(super) fn write(
        self,
        writer: &mut PageContentWriter<'_>,
        ir: &ContentOps,
        place: Option<u32>,
        report: &mut SanitiseReport,
    ) -> Result<()> {
        let name = ResourceName::new("Properties", self.name);
        if ir.resource_names().contains(&name) {
            writer.set_resource(&name, Object::Dict(self.list))?;
            report.hidden_content.push(
                Removed::new(RemovedKind::AlternateText, self.object)
                    .at(place)
                    .of_subtype(Some("marked-content".to_owned())),
            );
        }
        Ok(())
    }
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
    for (name, losing) in std::mem::take(&mut plan.lists) {
        let Some(value) = entry(doc, resources, "Properties", name.as_bytes())? else {
            continue;
        };
        let Some(list) = tolerant(doc.cos().deref(&value))?.and_then(|o| o.as_dict().cloned()) else {
            continue;
        };
        if !page::replacement_text(&list) {
            continue;
        }
        let object = walk::number(&value);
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
    // A list that was a direct dictionary is found again by what it holds.
    let direct: Vec<&Dict> = originals
        .iter()
        .filter(|o| o.object.is_none())
        .map(|o| &o.list)
        .collect();
    let mut held: Vec<bool> = vec![false; direct.len()];
    if !direct.is_empty() {
        for &num in &reached {
            let Some(object) = tolerant(doc.object(num))? else {
                continue;
            };
            let mut copy = (*object).clone();
            walk::each_dict(&mut copy, budget, &mut |dict| {
                if page::replacement_text(dict) {
                    for (found, list) in held.iter_mut().zip(&direct) {
                        *found |= *list == dict;
                    }
                }
                Ok(false)
            })?;
        }
    }
    let mut held = held.into_iter();
    let mut listed = BTreeSet::new();
    for original in originals {
        let survives = match original.object {
            Some(num) => reached.contains(&num),
            None => held.next().unwrap_or(false),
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

/// Clears the replacement text of the structure elements that own what a Form `XObject` lost:
/// the elements its `/StructParents` entry names for the MCIDs `touched`, or the one its
/// `/StructParent` names, and every element above them. What the parent tree can't name is
/// listed as kept.
pub(super) fn clear_form(
    doc: &mut laminapdf_model::Document,
    form: ObjRef,
    dict: &Dict,
    touched: &BTreeSet<i64>,
    report: &mut SanitiseReport,
    budget: &Budget,
) -> Result<()> {
    let mut elements = BTreeSet::new();
    let mut unknown = 0;
    if let Some(key) = dict.get_int("StructParents")
        && !touched.is_empty()
    {
        budget.charge()?;
        let slots = match crate::content::parent_tree_value(doc, key)? {
            Some(value) => tolerant(doc.cos().deref(&value))?.and_then(|o| o.as_array().map(<[Object]>::to_vec)),
            None => None,
        };
        for &mcid in touched {
            let slot = usize::try_from(mcid)
                .ok()
                .and_then(|i| slots.as_deref().and_then(|s| s.get(i)));
            match slot.and_then(Object::as_ref) {
                Some(element) => {
                    elements.insert(element);
                }
                None => unknown += 1,
            }
        }
    }
    if let Some(key) = dict.get_int("StructParent") {
        budget.charge()?;
        match crate::content::parent_tree_value(doc, key)?.and_then(|v| v.as_ref()) {
            Some(element) => {
                elements.insert(element);
            }
            None => unknown += 1,
        }
    }
    if unknown > 0 {
        report.hidden_kept.push(KeptItem::new(
            KeptKind::AlternateTextKept,
            Some(form.num),
            None,
            unknown,
        ));
    }
    clear_elements(doc, elements, None, report, budget)
}

/// Clears the replacement text of `elements` and of every element above them, up to the
/// structure tree root: any of them could stand in for content that went. Each element is read
/// once, and a parent chain longer than [`MAX_ANCESTORS`] stops there.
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
