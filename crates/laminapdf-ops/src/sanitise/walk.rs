//! What the strip ops share: a work budget, reading every object, the walk over every
//! dictionary an object holds, and deleting objects.

use std::sync::Arc;

use laminapdf_cos::{Dict, ObjRef, Object, ObjectLocation, tolerant};

use crate::error::{Error, Result};

/// The most links one chain walk follows (an action's `/Next`s, the items of an XFA array): a
/// hostile cycle or a huge chain ends here, counted before each step. A walk that reaches it
/// treats what it didn't see as outward, so its trigger goes.
pub(super) const MAX_CHAIN: usize = 10_000;

/// The most steps one sanitising op takes in all: every chain step, every dictionary and value
/// its walks visit, the post-removal scan's too, charged before each. A file that needs more
/// fails the op with `sanitise-incomplete`, so a sanitise never stops halfway and says it
/// finished.
const WORK_LIMIT: usize = 8_000_000;

/// How deep the walk over an object's own dictionaries and arrays goes. The reader's nesting
/// limit stops far sooner; a deeper object fails the op.
const MAX_DEPTH: usize = 256;

/// The work one op may still do, charged before each step.
#[derive(Debug)]
pub(super) struct Budget {
    left: usize,
}

impl Budget {
    pub(super) const fn new() -> Self {
        Self { left: WORK_LIMIT }
    }

    /// A budget of `steps`, for the tests that reach its end.
    #[cfg(test)]
    pub(super) const fn of(steps: usize) -> Self {
        Self { left: steps }
    }

    /// Takes one step.
    ///
    /// # Errors
    /// [`Error::SanitiseIncomplete`] when none is left.
    pub(super) fn charge(&mut self) -> Result<()> {
        match self.left.checked_sub(1) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(Error::SanitiseIncomplete(1)),
        }
    }
}

/// Object `num` with the generation it has now, for an edit.
pub(super) fn object_ref(doc: &laminapdf_model::Document, num: u32) -> ObjRef {
    let generation = match doc.cos().object_location(num) {
        Some(ObjectLocation::Offset { generation, .. }) => generation,
        _ => 0,
    };
    ObjRef::new(num, generation)
}

/// Every object that exists now, by number, with its value; one that can't be read is left out
/// (ADR 0003). The walk is as long as the cross-reference table, which the reader's limits
/// bound, and each object is charged to `budget`.
pub(super) fn every_object(doc: &laminapdf_model::Document, budget: &mut Budget) -> Result<Vec<(u32, Arc<Object>)>> {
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
pub(super) fn dict_of(object: &Object) -> Option<&Dict> {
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
/// What `edit` returns; [`Error::SanitiseIncomplete`] past the budget or [`MAX_DEPTH`].
pub(super) fn each_dict(
    object: &mut Object,
    budget: &mut Budget,
    edit: &mut dyn FnMut(&mut Dict) -> Result<bool>,
) -> Result<bool> {
    walk(object, 0, budget, edit)
}

fn walk(
    object: &mut Object,
    depth: usize,
    budget: &mut Budget,
    edit: &mut dyn FnMut(&mut Dict) -> Result<bool>,
) -> Result<bool> {
    budget.charge()?;
    if depth > MAX_DEPTH {
        return Err(Error::SanitiseIncomplete(1));
    }
    let mut changed = false;
    let dict = match object {
        Object::Dict(d) => d,
        Object::Stream(s) => &mut s.dict,
        Object::Array(items) => {
            for item in items {
                changed |= walk(item, depth + 1, budget, edit)?;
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
    budget: &mut Budget,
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

/// Whether object `num` exists now (an earlier removal may have deleted it).
pub(super) fn exists(doc: &mut laminapdf_model::Document, num: u32) -> Result<bool> {
    let r = object_ref(doc, num);
    Ok(doc.cos_mut().edit().get(r)?.is_some())
}

/// Deletes object `num` when it still exists.
pub(super) fn delete(doc: &mut laminapdf_model::Document, num: u32) -> Result<()> {
    if exists(doc, num)? {
        let r = object_ref(doc, num);
        doc.cos_mut().edit().delete(r)?;
    }
    Ok(())
}

/// The object number `value` names, when it is a reference.
pub(super) fn number(value: &Object) -> Option<u32> {
    value.as_ref().map(|r| r.num)
}
