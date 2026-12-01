//! What the strip ops share: reading every object, and taking keys out of one.

use std::sync::Arc;

use laminapdf_cos::{Dict, ObjRef, Object, ObjectLocation, tolerant};

use crate::error::Result;

/// The most links a chain walk follows (a field's `/Parent`s, an action's `/Next`s, the items of
/// an XFA array): a hostile cycle or a huge chain ends here, counted before each step.
pub(super) const MAX_CHAIN: usize = 10_000;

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
/// bound.
pub(super) fn every_object(doc: &laminapdf_model::Document) -> Result<Vec<(u32, Arc<Object>)>> {
    let numbers: Vec<u32> = doc.object_numbers().collect();
    let mut out = Vec::with_capacity(numbers.len());
    for num in numbers {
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

/// Takes `keys` out of object `num` (a dictionary or a stream's dictionary); returns what each
/// held, in `keys`' order (`None` where it had none). Nothing is written when none is there.
pub(super) fn take_keys(doc: &mut laminapdf_model::Document, num: u32, keys: &[&str]) -> Result<Vec<Option<Object>>> {
    let Some(object) = tolerant(doc.object(num))? else {
        return Ok(vec![None; keys.len()]);
    };
    let mut edited = (*object).clone();
    let dict = match &mut edited {
        Object::Dict(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return Ok(vec![None; keys.len()]),
    };
    let removed: Vec<Option<Object>> = keys.iter().map(|k| dict.remove(k)).collect();
    if removed.iter().any(Option::is_some) {
        let r = object_ref(doc, num);
        doc.cos_mut().edit().set(r, edited)?;
    }
    Ok(removed)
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

/// Runs `edit` on each direct annotation dictionary a page's `/Annots` lists (an indirect one is
/// an object of its own, which [`every_object`] reaches) with the page's object number, and
/// writes back each list it changed. `edit` says whether it changed the dictionary. A direct
/// page can't be edited, so its annotations are left; the post-removal scan then finds what
/// they hold.
pub(super) fn direct_annotations(
    doc: &mut laminapdf_model::Document,
    mut edit: impl FnMut(&laminapdf_model::Document, &mut Dict, u32) -> Result<bool>,
) -> Result<()> {
    let lists: Vec<(ObjRef, Object)> = doc
        .pages()?
        .iter()
        .filter_map(|p| Some((p.obj_ref()?, p.dict().get("Annots")?.clone())))
        .collect();
    for (page, annots) in lists {
        let (list, mut items) = match &annots {
            Object::Ref(r) => match tolerant(doc.object(r.num))?.as_deref() {
                Some(Object::Array(items)) => (Some(*r), items.clone()),
                _ => continue,
            },
            Object::Array(items) => (None, items.clone()),
            _ => continue,
        };
        let mut changed = false;
        for item in &mut items {
            if let Object::Dict(d) = item {
                changed |= edit(doc, d, page.num)?;
            }
        }
        if !changed {
            continue;
        }
        if let Some(r) = list {
            doc.cos_mut().edit().set(r, Object::Array(items))?;
        } else if let Some(Object::Dict(mut dict)) = tolerant(doc.object(page.num))?.as_deref().cloned() {
            dict.insert("Annots", Object::Array(items));
            doc.cos_mut().edit().set(page, Object::Dict(dict))?;
        }
    }
    Ok(())
}
