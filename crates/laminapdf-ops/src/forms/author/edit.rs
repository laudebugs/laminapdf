//! Reading and rewriting the dictionaries of fields and widgets the configuration ops change.

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{FieldKind, FieldValue, TerminalField};

use super::create::text_object;
use crate::annot::object_dict;
use crate::error::{Error, Result};
pub(super) use crate::pages::edit_dict;

/// How many `/Parent` links a walk up the field tree follows (a cycle in a hostile file ends it).
const MAX_DEPTH: usize = 64;

/// The object that holds `field`.
pub(super) fn field_object(field: &TerminalField) -> Result<ObjRef> {
    field
        .id
        .as_lamina_id()
        .obj_ref()
        .ok_or_else(|| Error::UnknownField(field.id.clone()))
}

/// The objects of `field`'s widgets.
pub(super) fn widget_objects(field: &TerminalField) -> Vec<ObjRef> {
    field
        .widgets
        .iter()
        .filter_map(|w| w.id.as_lamina_id().obj_ref())
        .collect()
}

/// Sets (or, for `None`, removes) `key` in a widget's `/MK`, wherever the dictionary lives.
pub(super) fn set_mk(
    doc: &mut laminapdf_model::Document,
    widget: ObjRef,
    key: &str,
    value: Option<&Object>,
) -> Result<()> {
    let Some(mut dict) = object_dict(doc, widget)? else {
        return Ok(());
    };
    let change = |mk: &mut Dict| match &value {
        Some(v) => {
            mk.insert(key, (*v).clone());
        }
        None => {
            mk.remove(key);
        }
    };
    match dict.get("MK").cloned() {
        Some(Object::Ref(r)) => edit_dict(doc, r, change),
        Some(Object::Dict(mut mk)) => {
            change(&mut mk);
            dict.insert("MK", Object::Dict(mk));
            Ok(doc.cos_mut().edit().set(widget, Object::Dict(dict))?)
        }
        _ => {
            let mut mk = Dict::new();
            change(&mut mk);
            if !mk.is_empty() {
                dict.insert("MK", Object::Dict(mk));
                doc.cos_mut().edit().set(widget, Object::Dict(dict))?;
            }
            Ok(())
        }
    }
}

/// The `/AA` dictionary an entry holds, whether direct or an object of its own; empty for none.
pub(super) fn aa_from(doc: &laminapdf_model::Document, value: Option<&Object>) -> Result<Dict> {
    Ok(match value {
        Some(Object::Dict(d)) => d.clone(),
        Some(Object::Ref(r)) => object_dict(doc, *r)?.unwrap_or_default(),
        _ => Dict::new(),
    })
}

/// The items of the array `value` is, or refers to; none when it isn't one.
pub(super) fn array_items(doc: &laminapdf_model::Document, value: Option<&Object>) -> Result<Vec<Object>> {
    let Some(value) = value else { return Ok(Vec::new()) };
    Ok(laminapdf_cos::tolerant(doc.deref(value))?
        .and_then(|o| o.as_array().map(<[Object]>::to_vec))
        .unwrap_or_default())
}

/// The objects above `r`, nearest first (to a bounded depth).
pub(super) fn ancestors(doc: &laminapdf_model::Document, r: ObjRef) -> Result<Vec<(ObjRef, Dict)>> {
    let mut out: Vec<(ObjRef, Dict)> = Vec::new();
    let mut at = object_dict(doc, r)?.and_then(|d| d.get("Parent").and_then(Object::as_ref));
    while let Some(parent) = at {
        if out.len() >= MAX_DEPTH || parent == r || out.iter().any(|(p, _)| *p == parent) {
            break;
        }
        let Some(dict) = object_dict(doc, parent)? else { break };
        at = dict.get("Parent").and_then(Object::as_ref);
        out.push((parent, dict));
    }
    Ok(out)
}

/// Whether a field above `r` holds `key`, which the field inherits unless it holds its own.
pub(super) fn inherited(doc: &laminapdf_model::Document, r: ObjRef, key: &str) -> Result<bool> {
    Ok(ancestors(doc, r)?.iter().any(|(_, d)| d.get(key).is_some()))
}

/// The entries a field takes from the fields above it (§12.7.4.1) that it doesn't hold itself,
/// copied into `dict`, so moving it under other parents leaves it as it was; `/Ff` is the
/// field's effective flags and `/FT` its kind's.
pub(super) fn materialize(doc: &laminapdf_model::Document, field: &TerminalField, dict: &mut Dict) -> Result<()> {
    let up = ancestors(doc, field_object(field)?)?;
    for key in ["FT", "DA", "Q", "MaxLen", "Opt", "V", "DV", "Ff"] {
        if dict.get(key).is_none()
            && let Some(value) = up.iter().find_map(|(_, d)| d.get(key))
        {
            dict.insert(key, value.clone());
        }
    }
    Ok(())
}

/// `/V` or `/DV` for `value` read against `field` (its options and on-states), and the options'
/// positions it selects (a list box's `/I`).
///
/// # Errors
/// `field-value-invalid` with `kind`, `max-len`, `state`, `option` or `count`.
pub(super) fn value_object(
    field: &TerminalField,
    options: &[(String, String)],
    max_len: Option<u32>,
    value: &FieldValue,
) -> Result<Option<(Object, Vec<usize>)>> {
    let bad = |reason| Err(Error::FieldValueInvalid { reason });
    let multi = field.flags.has(laminapdf_model::FieldFlags::MULTI_SELECT);
    let editable = field.flags.has(laminapdf_model::FieldFlags::EDIT);
    Ok(Some(match (field.kind, value) {
        (_, FieldValue::Clear) => return Ok(None),
        (FieldKind::Text, FieldValue::Text(t)) => {
            if max_len.is_some_and(|n| t.chars().count() > n as usize) {
                return bad("max-len");
            }
            (text_object(t), Vec::new())
        }
        (FieldKind::CheckBox | FieldKind::RadioGroup, FieldValue::Button(None)) => (Object::name("Off"), Vec::new()),
        (FieldKind::CheckBox | FieldKind::RadioGroup, FieldValue::Button(Some(s))) => {
            let state = field
                .on_states()
                .into_iter()
                .find(|st| st == s)
                .or_else(|| field.state_exporting(s));
            match state {
                Some(state) => (Object::name(state), Vec::new()),
                None => return bad("state"),
            }
        }
        (FieldKind::ComboBox | FieldKind::ListBox, FieldValue::Choice(chosen)) => {
            if chosen.is_empty() && field.kind == FieldKind::ListBox {
                return Ok(None);
            }
            if chosen.is_empty() || (chosen.len() > 1 && !(multi && field.kind == FieldKind::ListBox)) {
                return bad("count");
            }
            let mut selected = Vec::new();
            for c in chosen {
                match options.iter().position(|(export, _)| export == c) {
                    Some(i) => selected.push(i),
                    None if editable && field.kind == FieldKind::ComboBox => {}
                    None => return bad("option"),
                }
            }
            let object = if multi && field.kind == FieldKind::ListBox {
                Object::Array(chosen.iter().map(|c| text_object(c)).collect())
            } else {
                text_object(chosen.first().map_or("", String::as_str))
            };
            (object, selected)
        }
        _ => return bad("kind"),
    }))
}

/// A push button widget's caption: its `/MK /CA`.
pub(super) fn mk_caption(doc: &laminapdf_model::Document, widget: ObjRef) -> Result<Option<String>> {
    let Some(dict) = object_dict(doc, widget)? else {
        return Ok(None);
    };
    let mk = match dict.get("MK") {
        Some(v) => laminapdf_cos::tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    };
    let Some(ca) = mk.and_then(|m| m.get("CA").cloned()) else {
        return Ok(None);
    };
    Ok(laminapdf_cos::tolerant(doc.deref(&ca))?.and_then(|o| match &*o {
        Object::String(s) => Some(laminapdf_syntax::text::decode_text_string(&s.bytes)),
        _ => None,
    }))
}
