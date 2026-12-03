//! What the strip ops share: a work budget, reading every object, the walk over every
//! dictionary an object holds, and deleting objects. Applying redactions walks its draw graph
//! with the same budget and helpers.

use std::cell::Cell;
use std::sync::Arc;

use laminapdf_cos::{Dict, ObjRef, Object, ObjectLocation, tolerant};

use crate::error::{Error, Result};

/// The most links one chain walk follows (an action's `/Next`s, the items of an XFA array): a
/// hostile cycle or a huge chain ends here, counted before each step. A walk that reaches it
/// treats what it didn't see as outward, so its trigger goes.
pub(super) const MAX_CHAIN: usize = 10_000;

/// The most steps one sanitising op takes in all, shared by every walk: each object read, each
/// dictionary and array visited (never a number or a name inside one), each chain link and each
/// step of an action target check, the post-removal scan's too, charged before each (a target
/// check's own bounded steps just after it). Ordinary files take a few dozen steps an object;
/// one that needs more fails the op with `sanitise-limit` (kind `limit`), so a sanitise never
/// stops halfway and says it finished. Redaction's draw graph spends a budget of its own of the
/// same size, and turns running out into `limit-exceeded`.
const WORK_LIMIT: usize = 64_000_000;

/// How deep the walk over an object's own dictionaries and arrays goes. The reader's nesting
/// limit stops far sooner; a deeper object fails the op.
pub(crate) const MAX_DEPTH: usize = 256;

/// The work one op may still do, charged before each step; every walk of the op shares it.
#[derive(Debug)]
pub(crate) struct Budget {
    left: Cell<usize>,
}

impl Budget {
    pub(crate) const fn new() -> Self {
        Self {
            left: Cell::new(WORK_LIMIT),
        }
    }

    /// A budget of `steps`, for the tests that reach its end.
    #[cfg(test)]
    pub(super) const fn of(steps: usize) -> Self {
        Self { left: Cell::new(steps) }
    }

    /// The steps left.
    pub(super) fn left(&self) -> u64 {
        u64::try_from(self.left.get()).unwrap_or(u64::MAX)
    }

    /// Takes `steps` steps at once: work done in a walk this budget couldn't stop, such as the
    /// interpreter's operators over a page, counted after it.
    ///
    /// # Errors
    /// [`Error::SanitiseLimit`] when fewer are left.
    #[cfg(feature = "content-edit")]
    pub(crate) fn spend(&self, steps: usize) -> Result<()> {
        let left = self.left.get().checked_sub(steps);
        self.left.set(left.unwrap_or(0));
        left.map(|_| ()).ok_or(Error::SanitiseLimit)
    }

    /// Takes one step.
    ///
    /// # Errors
    /// [`Error::SanitiseLimit`] when none is left.
    pub(crate) fn charge(&self) -> Result<()> {
        match self.left.get().checked_sub(1) {
            Some(left) => {
                self.left.set(left);
                Ok(())
            }
            None => Err(Error::SanitiseLimit),
        }
    }
}

/// Object `num` with the generation it has now, for an edit.
pub(crate) fn object_ref(doc: &laminapdf_model::Document, num: u32) -> ObjRef {
    let generation = match doc.cos().object_location(num) {
        Some(ObjectLocation::Offset { generation, .. }) => generation,
        _ => 0,
    };
    ObjRef::new(num, generation)
}

/// Every object that exists now, by number, with its value; one that can't be read is left out
/// (ADR 0003). The walk is as long as the cross-reference table, which the reader's limits
/// bound, and each object is charged to `budget`.
pub(crate) fn every_object(doc: &laminapdf_model::Document, budget: &Budget) -> Result<Vec<(u32, Arc<Object>)>> {
    let numbers: Vec<u32> = doc.object_numbers().collect();
    let mut out = Vec::with_capacity(numbers.len());
    for num in numbers {
        budget.charge()?;
        if let Some(object) = tolerant(doc.object(num))? {
            out.push((num, object));
        }
    }
    Ok(out)
}

/// The dictionary of a dictionary or stream object.
pub(crate) fn dict_of(object: &Object) -> Option<&Dict> {
    match object {
        Object::Dict(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

/// Runs `edit` on every dictionary `object` holds, its own (a stream's too) and every direct
/// one inside it, at any depth, outermost first: references are not followed, since each object
/// gets its own turn. `edit` says whether it changed the dictionary; the walk goes on into
/// what is left of it. Whether anything changed.
///
/// # Errors
/// What `edit` returns; [`Error::SanitiseLimit`] past the budget or [`MAX_DEPTH`].
pub(super) fn each_dict(
    object: &mut Object,
    budget: &Budget,
    edit: &mut dyn FnMut(&mut Dict) -> Result<bool>,
) -> Result<bool> {
    walk(object, 0, budget, edit)
}

fn walk(
    object: &mut Object,
    depth: usize,
    budget: &Budget,
    edit: &mut dyn FnMut(&mut Dict) -> Result<bool>,
) -> Result<bool> {
    budget.charge()?;
    if depth > MAX_DEPTH {
        return Err(Error::SanitiseLimit);
    }
    let mut changed = false;
    let dict = match object {
        Object::Dict(d) => d,
        Object::Stream(s) => &mut s.dict,
        Object::Array(items) => {
            // Only what can hold a dictionary is walked (and charged): never a number or a name.
            for item in items {
                if matches!(item, Object::Dict(_) | Object::Array(_)) {
                    changed |= walk(item, depth + 1, budget, edit)?;
                }
            }
            return Ok(changed);
        }
        _ => return Ok(false),
    };
    changed |= edit(dict)?;
    for (_, value) in dict.iter_mut() {
        if matches!(value, Object::Dict(_) | Object::Array(_)) {
            changed |= walk(value, depth + 1, budget, edit)?;
        }
    }
    Ok(changed)
}

/// Runs `edit` on every dictionary of every object (see [`each_dict`]) with its object's
/// number, and writes back each object it changed.
pub(super) fn edit_every_dict(
    doc: &mut laminapdf_model::Document,
    budget: &Budget,
    mut edit: impl FnMut(&laminapdf_model::Document, &mut Dict, u32) -> Result<bool>,
) -> Result<()> {
    for (num, object) in every_object(doc, budget)? {
        let mut edited = (*object).clone();
        let changed = each_dict(&mut edited, budget, &mut |dict| edit(doc, dict, num))?;
        if changed {
            let r = object_ref(doc, num);
            doc.cos_mut().edit().set(r, edited)?;
        }
    }
    Ok(())
}

/// How many times each object is referenced: from the trailer and from every object, through
/// its direct dictionaries and arrays at any depth. Charged per object and per dictionary or
/// array, never per number or name.
pub(super) fn reference_counts(
    doc: &laminapdf_model::Document,
    budget: &Budget,
) -> Result<std::collections::BTreeMap<u32, usize>> {
    let mut counts = std::collections::BTreeMap::new();
    for (_, value) in doc.trailer().iter() {
        count_refs(value, 0, budget, &mut counts)?;
    }
    for (_, object) in every_object(doc, budget)? {
        count_refs(&object, 0, budget, &mut counts)?;
    }
    Ok(counts)
}

fn count_refs(
    value: &Object,
    depth: usize,
    budget: &Budget,
    counts: &mut std::collections::BTreeMap<u32, usize>,
) -> Result<()> {
    match value {
        Object::Ref(r) => *counts.entry(r.num).or_insert(0) += 1,
        Object::Array(items) => {
            budget.charge()?;
            if depth > MAX_DEPTH {
                return Err(Error::SanitiseLimit);
            }
            for item in items {
                count_refs(item, depth + 1, budget, counts)?;
            }
        }
        Object::Dict(_) | Object::Stream(_) => {
            budget.charge()?;
            if depth > MAX_DEPTH {
                return Err(Error::SanitiseLimit);
            }
            if let Some(dict) = dict_of(value) {
                for (_, v) in dict.iter() {
                    count_refs(v, depth + 1, budget, counts)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Whether object `num` exists now (an earlier removal may have deleted it).
pub(super) fn exists(doc: &mut laminapdf_model::Document, num: u32) -> Result<bool> {
    let r = object_ref(doc, num);
    Ok(doc.cos_mut().edit().get(r)?.is_some())
}

/// Deletes object `num` when it still exists.
pub(crate) fn delete(doc: &mut laminapdf_model::Document, num: u32) -> Result<()> {
    if exists(doc, num)? {
        let r = object_ref(doc, num);
        doc.cos_mut().edit().delete(r)?;
    }
    Ok(())
}

/// The keys of a stream dictionary that read its data from another file (ISO 32000-2 §7.3.8.2).
pub(super) const EXTERNAL_DATA: [&str; 3] = ["F", "FFilter", "FDecodeParms"];

/// The name at `key` of `dict`, read through a reference as a viewer would.
pub(super) fn name(doc: &laminapdf_model::Document, dict: &Dict, key: &str) -> Result<Option<Vec<u8>>> {
    let Some(value) = dict.get(key) else { return Ok(None) };
    Ok(match tolerant(doc.cos().deref(value))?.as_deref() {
        Some(Object::Name(n)) => Some(n.as_bytes().to_vec()),
        _ => None,
    })
}

/// The object number `value` names, when it is a reference.
pub(crate) fn number(value: &Object) -> Option<u32> {
    value.as_ref().map(|r| r.num)
}

/// Every object the full writer reaches from the trailer (every key but `/ID` and the
/// cross-reference keys), by number, each read once; with `skip`, the catalog's entry of that
/// name isn't followed. Charged per object, dictionary and array.
///
/// # Errors
/// [`Error::SanitiseLimit`] past the budget; reading errors that must propagate.
#[cfg(feature = "content-edit")]
pub(crate) fn reachable(
    doc: &laminapdf_model::Document,
    budget: &Budget,
    skip: Option<&str>,
) -> Result<std::collections::BTreeSet<u32>> {
    let root = doc.trailer().get("Root").and_then(number);
    let mut seen = std::collections::BTreeSet::new();
    let mut stack: Vec<Object> = doc
        .trailer()
        .iter()
        .filter(|(k, _)| !matches!(k.as_bytes(), b"ID" | b"Size" | b"Prev" | b"XRefStm"))
        .map(|(_, v)| v.clone())
        .collect();
    while let Some(value) = stack.pop() {
        let (value, from) = match &value {
            Object::Ref(r) => {
                if !seen.insert(r.num) {
                    continue;
                }
                match tolerant(doc.object(r.num))? {
                    Some(v) => ((*v).clone(), Some(r.num)),
                    None => continue,
                }
            }
            Object::Array(_) | Object::Dict(_) | Object::Stream(_) => (value, None),
            _ => continue,
        };
        budget.charge()?;
        match value {
            Object::Array(items) => stack.extend(items),
            Object::Dict(_) | Object::Stream(_) => {
                if let Some(dict) = dict_of(&value) {
                    let skipped = |k: &laminapdf_cos::Name| {
                        from.is_some() && from == root && skip.is_some_and(|s| k.as_bytes() == s.as_bytes())
                    };
                    stack.extend(dict.iter().filter(|(k, _)| !skipped(k)).map(|(_, v)| v.clone()));
                }
            }
            _ => {}
        }
    }
    Ok(seen)
}
