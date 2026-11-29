//! What still names a field after it is deleted: the field lists of `ResetForm` and `SubmitForm`
//! actions and of a signature field's `/Lock` (cleaned where other names are left, since an
//! empty list means every field), and calculations that read it. Scripts that name it in other
//! ways are the behaviour todo's to find (E9g).

use laminapdf_cos::{Dict, ObjRef, Object};

use crate::annot::{every_annotation, object_dict};
use crate::error::Result;

/// Takes `name` (or any of `objects`) out of the field lists the file's widgets hold, unless that
/// would empty a list; returns each `(name, holder)` that still mentions the field: the ID of a
/// widget whose list names only it, and of a field whose calculation reads it.
pub(super) fn clean(
    doc: &mut laminapdf_model::Document,
    name: &str,
    objects: &[ObjRef],
) -> Result<Vec<(String, String)>> {
    let mut left = Vec::new();
    for (_, annots) in every_annotation(doc)? {
        for annot in annots {
            let Some(r) = annot.id.as_lamina_id().obj_ref() else {
                continue;
            };
            let Some(mut dict) = object_dict(doc, r)? else { continue };
            let (changed, mentioned) = prune_dict(doc, &mut dict, name, objects)?;
            if changed {
                doc.cos_mut().edit().set(r, Object::Dict(dict))?;
            }
            if mentioned {
                left.push((name.to_owned(), annot.id.to_string()));
            }
        }
    }
    for field in doc.form()?.fields {
        let calculate = doc.field_behaviour(&field)?.calculate;
        if calculate.is_some_and(|c| c.fields.iter().any(|f| f == name)) {
            left.push((name.to_owned(), field.id.to_string()));
        }
    }
    Ok(left)
}

/// Prunes the action and the lock of one widget dictionary; whether it changed, and whether a
/// list was left because it named only the deleted field.
fn prune_dict(
    doc: &laminapdf_model::Document,
    dict: &mut Dict,
    name: &str,
    objects: &[ObjRef],
) -> Result<(bool, bool)> {
    let (mut changed, mut mentioned) = (false, false);
    for key in ["A", "Lock"] {
        let Some(Object::Dict(inner)) = dict.get(key).cloned() else {
            continue;
        };
        let is_form_action = inner
            .get_name("S")
            .is_some_and(|s| s == b"ResetForm" || s == b"SubmitForm");
        if key == "A" && !is_form_action {
            continue;
        }
        let mut inner = inner;
        let outcome = prune_list(doc, &mut inner, name, objects)?;
        if outcome == Pruned::Removed {
            dict.insert(key, Object::Dict(inner));
            changed = true;
        }
        mentioned |= outcome == Pruned::Kept;
    }
    Ok((changed, mentioned))
}

#[derive(Debug, PartialEq, Eq)]
enum Pruned {
    /// The list doesn't name the field.
    Absent,
    /// The field's entries are gone and others remain.
    Removed,
    /// The list names only the field: it stays, since an empty list means every field.
    Kept,
}

fn prune_list(doc: &laminapdf_model::Document, owner: &mut Dict, name: &str, objects: &[ObjRef]) -> Result<Pruned> {
    let Some(Object::Array(items)) = owner.get("Fields").cloned() else {
        return Ok(Pruned::Absent);
    };
    let names = |o: &Object| -> Result<bool> {
        Ok(match o {
            Object::Ref(r) => objects.contains(r),
            Object::String(s) => laminapdf_syntax::text::decode_text_string(&s.bytes) == name,
            other => match laminapdf_cos::tolerant(doc.deref(other))?.as_deref() {
                Some(Object::String(s)) => laminapdf_syntax::text::decode_text_string(&s.bytes) == name,
                _ => false,
            },
        })
    };
    let mut kept = Vec::new();
    let mut any = false;
    for item in items {
        if names(&item)? {
            any = true;
        } else {
            kept.push(item);
        }
    }
    Ok(match (any, kept.is_empty()) {
        (false, _) => Pruned::Absent,
        (true, true) => Pruned::Kept,
        (true, false) => {
            owner.insert("Fields", Object::Array(kept));
            Pruned::Removed
        }
    })
}
