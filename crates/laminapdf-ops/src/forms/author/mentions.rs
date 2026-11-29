//! What names a field when it is deleted, renamed or split from its widget: the field lists of
//! `ResetForm` and `SubmitForm` actions (on a field or widget, in `/A`, in `/AA` and down `/Next`
//! chains) and of an unsigned
//! signature field's `/Lock`, cleaned where other names are left, since an empty list means every
//! field; and calculations that read it. A list on a signed field is left alone, since changing
//! the field would change what was signed. Scripts that name it in other ways are left to the
//! script-editing round of the E9 plan.

use std::collections::BTreeSet;

use laminapdf_cos::{Dict, ObjRef, Object};

use crate::annot::{every_annotation, object_dict};
use crate::error::Result;

/// How deep `/Next` chains are followed.
const MAX_DEPTH: usize = 8;

/// What happens to each entry of a field list that names the field.
#[derive(Clone, Copy)]
pub(super) enum Rewrite<'a> {
    /// It leaves the list, unless that would empty it (the field is deleted).
    Remove,
    /// The field's object, named by reference, is now this one (a field split from its widget).
    Ref(ObjRef),
    /// The field's name, written as text, is now this one (the field is renamed).
    Name(&'a str),
    /// Nothing changes: the lists that name the field are only reported (a field moves out of the
    /// group the lists name).
    Keep,
}

/// The field being deleted, renamed or split.
struct Target<'a> {
    name: &'a str,
    objects: &'a [ObjRef],
    rewrite: Rewrite<'a>,
}

/// What a pass over one object found.
#[derive(Default)]
struct Found {
    changed: bool,
    mentioned: bool,
}

/// Takes the field's name (or any of its objects) out of the field lists the file's fields and
/// widgets hold, unless that would empty a list; returns each `(name, holder)` that still
/// mentions the field: the ID of an object whose list names only it, or sits on a signed field,
/// and of a field whose calculation reads it.
pub(super) fn clean(
    doc: &mut laminapdf_model::Document,
    name: &str,
    objects: &[ObjRef],
    rewrite: Rewrite<'_>,
) -> Result<Vec<(String, String)>> {
    let target = Target { name, objects, rewrite };
    let form = doc.form()?;
    let mut holders: BTreeSet<ObjRef> = BTreeSet::new();
    let mut signed: BTreeSet<ObjRef> = BTreeSet::new();
    for field in &form.fields {
        for id in std::iter::once(&field.id).chain(&field.shared) {
            if let Some(r) = id.as_lamina_id().obj_ref() {
                holders.insert(r);
                if field.signed {
                    signed.insert(r);
                }
            }
        }
        holders.extend(field.widgets.iter().filter_map(|w| w.id.as_lamina_id().obj_ref()));
    }
    for (_, annots) in every_annotation(doc)? {
        holders.extend(annots.iter().filter_map(|a| a.id.as_lamina_id().obj_ref()));
    }
    let mut left = Vec::new();
    for r in holders {
        let Some(mut dict) = object_dict(doc, r)? else { continue };
        let found = prune_holder(doc, &mut dict, &target, signed.contains(&r))?;
        if found.changed {
            doc.cos_mut().edit().set(r, Object::Dict(dict))?;
        }
        if found.mentioned {
            left.push((name.to_owned(), laminapdf_model::FieldId::object(r).to_string()));
        }
    }
    // A calculation names fields, not objects: it breaks when the name goes, not when the object does.
    for field in form
        .fields
        .iter()
        .filter(|_| !matches!(rewrite, Rewrite::Ref(_) | Rewrite::Keep))
    {
        let calculate = doc.field_behaviour(field)?.calculate;
        if calculate.is_some_and(|c| c.fields.iter().any(|f| f == name)) && !objects.contains(&obj_of(field)) {
            left.push((name.to_owned(), field.id.to_string()));
        }
    }
    Ok(left)
}

fn obj_of(field: &laminapdf_model::TerminalField) -> ObjRef {
    field.id.as_lamina_id().obj_ref().unwrap_or(ObjRef::new(0, 0))
}

/// Prunes `/A`, `/AA` and `/Lock` of one field or widget dictionary.
fn prune_holder(
    doc: &mut laminapdf_model::Document,
    dict: &mut Dict,
    target: &Target<'_>,
    signed: bool,
) -> Result<Found> {
    let mut found = Found::default();
    let mut visited = BTreeSet::new();
    if let Some(a) = dict.get("A").cloned()
        && let Some(new) = prune_action(doc, &a, target, 0, &mut visited, &mut found)?
    {
        dict.insert("A", new);
        found.changed = true;
    }
    if let Some(aa) = dict.get("AA").cloned()
        && let Some(new) = prune_triggers(doc, &aa, target, &mut visited, &mut found)?
    {
        dict.insert("AA", new);
        found.changed = true;
    }
    if let Some(lock) = dict.get("Lock").cloned() {
        if signed {
            found.mentioned |= names_it(doc, &lock, target)?;
        } else if let Some(new) = prune_owner(doc, &lock, target, &mut found)? {
            dict.insert("Lock", new);
            found.changed = true;
        }
    }
    Ok(found)
}

/// `/AA`: each trigger's action. A dictionary in an indirect object is changed where it lives.
fn prune_triggers(
    doc: &mut laminapdf_model::Document,
    aa: &Object,
    target: &Target<'_>,
    visited: &mut BTreeSet<u32>,
    found: &mut Found,
) -> Result<Option<Object>> {
    let (mut dict, at) = match aa {
        Object::Dict(d) => (d.clone(), None),
        Object::Ref(r) => match object_dict(doc, *r)? {
            Some(d) => (d, Some(*r)),
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let mut changed = false;
    let entries: Vec<(laminapdf_cos::Name, Object)> = dict.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    for (key, action) in entries {
        if let Some(new) = prune_action(doc, &action, target, 0, visited, found)? {
            dict.insert(key, new);
            changed = true;
        }
    }
    Ok(match (changed, at) {
        (false, _) => None,
        (true, Some(r)) => {
            doc.cos_mut().edit().set(r, Object::Dict(dict))?;
            None
        }
        (true, None) => Some(Object::Dict(dict)),
    })
}

/// An action and what follows it in `/Next`. Returns the replacement of an inline value; an
/// indirect action is changed where it lives, and the cycle guard keeps each object to one visit.
fn prune_action(
    doc: &mut laminapdf_model::Document,
    value: &Object,
    target: &Target<'_>,
    depth: usize,
    visited: &mut BTreeSet<u32>,
    found: &mut Found,
) -> Result<Option<Object>> {
    if depth > MAX_DEPTH {
        return Ok(None);
    }
    match value {
        Object::Array(items) => {
            let mut out = items.clone();
            let mut changed = false;
            for item in &mut out {
                if let Some(new) = prune_action(doc, item, target, depth + 1, visited, found)? {
                    *item = new;
                    changed = true;
                }
            }
            Ok(changed.then_some(Object::Array(out)))
        }
        Object::Ref(r) => {
            if !visited.insert(r.num) {
                return Ok(None);
            }
            let Some(dict) = object_dict(doc, *r)? else {
                return Ok(None);
            };
            if let Some(new) = prune_action_dict(doc, dict, target, depth, visited, found)? {
                doc.cos_mut().edit().set(*r, new)?;
            }
            Ok(None)
        }
        Object::Dict(dict) => prune_action_dict(doc, dict.clone(), target, depth, visited, found),
        _ => Ok(None),
    }
}

fn prune_action_dict(
    doc: &mut laminapdf_model::Document,
    mut dict: Dict,
    target: &Target<'_>,
    depth: usize,
    visited: &mut BTreeSet<u32>,
    found: &mut Found,
) -> Result<Option<Object>> {
    let mut changed = false;
    if dict
        .get_name("S")
        .is_some_and(|s| s == b"ResetForm" || s == b"SubmitForm")
        && let Some(new) = prune_list(doc, &mut dict, target, found)?
    {
        changed |= new;
    }
    if let Some(next) = dict.get("Next").cloned()
        && let Some(new) = prune_action(doc, &next, target, depth + 1, visited, found)?
    {
        dict.insert("Next", new);
        changed = true;
    }
    Ok(changed.then_some(Object::Dict(dict)))
}

/// A `/Lock` dictionary, inline or indirect: its `/Fields` list is pruned.
fn prune_owner(
    doc: &mut laminapdf_model::Document,
    value: &Object,
    target: &Target<'_>,
    found: &mut Found,
) -> Result<Option<Object>> {
    match value {
        Object::Dict(d) => {
            let mut d = d.clone();
            Ok(prune_list(doc, &mut d, target, found)?
                .unwrap_or(false)
                .then_some(Object::Dict(d)))
        }
        Object::Ref(r) => {
            let Some(mut d) = object_dict(doc, *r)? else {
                return Ok(None);
            };
            if prune_list(doc, &mut d, target, found)?.unwrap_or(false) {
                doc.cos_mut().edit().set(*r, Object::Dict(d))?;
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// Whether the `/Lock` value's field list names the field.
fn names_it(doc: &laminapdf_model::Document, value: &Object, target: &Target<'_>) -> Result<bool> {
    let dict = match value {
        Object::Dict(d) => Some(d.clone()),
        Object::Ref(r) => object_dict(doc, *r)?,
        _ => None,
    };
    let Some(dict) = dict else { return Ok(false) };
    let Some(items) = list_of(doc, &dict)? else {
        return Ok(false);
    };
    for item in &items.0 {
        if names(doc, item, target)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The `/Fields` array of `owner` and the object it lives in, when it is indirect.
fn list_of(doc: &laminapdf_model::Document, owner: &Dict) -> Result<Option<(Vec<Object>, Option<ObjRef>)>> {
    Ok(match owner.get("Fields") {
        Some(Object::Array(items)) => Some((items.clone(), None)),
        Some(Object::Ref(r)) => laminapdf_cos::tolerant(doc.deref(&Object::Ref(*r)))?
            .and_then(|o| o.as_array().map(<[Object]>::to_vec))
            .map(|items| (items, Some(*r))),
        _ => None,
    })
}

fn names(doc: &laminapdf_model::Document, item: &Object, target: &Target<'_>) -> Result<bool> {
    Ok(match item {
        Object::Ref(r) => target.objects.contains(r),
        Object::String(s) => is_name(&s.bytes, target),
        _ => false,
    })
    .and_then(|direct: bool| {
        if direct {
            return Ok(true);
        }
        match item {
            Object::Ref(r) => Ok(matches!(
                laminapdf_cos::tolerant(doc.deref(&Object::Ref(*r)))?.as_deref(),
                Some(Object::String(s)) if is_name(&s.bytes, target)
            )),
            _ => Ok(false),
        }
    })
}

fn is_name(bytes: &[u8], target: &Target<'_>) -> bool {
    !target.name.is_empty() && laminapdf_syntax::text::decode_text_string(bytes) == target.name
}

/// Prunes `owner`'s `/Fields` list. `Some(true)` when entries were removed from the list (an
/// indirect array is changed where it lives; an inline one is changed in `owner`); records a
/// mention when the list names only the field.
fn prune_list(
    doc: &mut laminapdf_model::Document,
    owner: &mut Dict,
    target: &Target<'_>,
    found: &mut Found,
) -> Result<Option<bool>> {
    let Some((items, at)) = list_of(doc, owner)? else {
        return Ok(None);
    };
    let mut kept = Vec::new();
    let mut any = false;
    for item in items {
        if names(doc, &item, target)? {
            any = true;
            match target.rewrite {
                Rewrite::Remove => {}
                Rewrite::Ref(now) => kept.push(Object::Ref(now)),
                Rewrite::Name(to) => kept.push(super::create::text_object(to)),
                Rewrite::Keep => {
                    found.mentioned = true;
                    kept.push(item);
                }
            }
        } else {
            kept.push(item);
        }
    }
    if !any || matches!(target.rewrite, Rewrite::Keep) {
        return Ok(Some(false));
    }
    if kept.is_empty() {
        found.mentioned = true;
        return Ok(Some(false));
    }
    if let Some(r) = at {
        doc.cos_mut().edit().set(r, Object::Array(kept))?;
        return Ok(Some(false));
    }
    owner.insert("Fields", Object::Array(kept));
    Ok(Some(true))
}
