//! The form dictionary and the field tree around a new field: `/AcroForm` and its `/DR` fonts,
//! and each list a field joins (`/Fields`, `/Kids`).

use laminapdf_cos::{Dict, Name, ObjRef, Object, tolerant};

use super::create::dict_of;
use crate::annot::object_dict;
use crate::error::Result;

/// A font dictionary for a resource name of `/DR`.
fn standard_font(resource: &str) -> Dict {
    let base = match resource {
        "TiRo" => "Times-Roman",
        "Cour" => "Courier",
        "ZaDb" => "ZapfDingbats",
        _ => "Helvetica",
    };
    let mut font = dict_of([
        ("Type", Object::name("Font")),
        ("Subtype", Object::name("Type1")),
        ("BaseFont", Object::name(base)),
    ]);
    if resource != "ZaDb" {
        font.insert("Encoding", Object::name("WinAnsiEncoding"));
    }
    font
}

/// The form dictionary as the catalog holds it (a reference or direct) and read: `None` for either
/// when the file has no form.
pub(super) fn read_form(doc: &laminapdf_model::Document) -> Result<(Option<Object>, Option<Dict>)> {
    let held = doc.catalog()?.get("AcroForm").cloned();
    let form = match &held {
        Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    };
    Ok((held, form))
}

/// Writes the form dictionary `acro` back where `held` (what the catalog has) had it.
pub(super) fn write_form(doc: &mut laminapdf_model::Document, held: Option<&Object>, acro: Dict) -> Result<()> {
    match held {
        Some(Object::Ref(r)) => doc.cos_mut().edit().set(*r, Object::Dict(acro))?,
        _ => laminapdf_model::set_catalog_entry(&mut doc.cos_mut().edit(), "AcroForm", Some(Object::Dict(acro)))?,
    }
    Ok(())
}

/// Makes sure the form exists and its `/DR` has the fonts named in `fonts` (and the defaults, in
/// a form made here). A form made here has `/Fields`, a default `/DA` and a `/DR` of Helvetica
/// and `ZapfDingbats`; it never sets `/NeedAppearances`.
pub(super) fn ensure_form(doc: &mut laminapdf_model::Document, fonts: &[&str]) -> Result<()> {
    let (acro_value, existing) = read_form(doc)?;
    let created = existing.is_none();
    let mut acro = existing.unwrap_or_default();
    let mut needed: Vec<&str> = fonts.to_vec();
    if created {
        acro.insert("DA", super::create::text_object("/Helv 0 Tf 0 g"));
        acro.insert("Fields", Object::Array(Vec::new()));
        needed.extend(["Helv", "ZaDb"]);
    }
    let dr_value = acro.get("DR").cloned();
    let mut dr = match &dr_value {
        Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    }
    .unwrap_or_default();
    let font_value = dr.get("Font").cloned();
    let mut font_dict = match &font_value {
        Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    }
    .unwrap_or_default();
    let mut added = false;
    for resource in needed {
        if font_dict.get(resource).is_none() {
            let font = doc.cos_mut().edit().create(Object::Dict(standard_font(resource)))?;
            font_dict.insert(Name::from(resource), Object::Ref(font));
            added = true;
        }
    }
    if added {
        if let Some(Object::Ref(r)) = font_value {
            doc.cos_mut().edit().set(r, Object::Dict(font_dict))?;
        } else {
            dr.insert("Font", Object::Dict(font_dict));
            if let Some(Object::Ref(r)) = dr_value {
                doc.cos_mut().edit().set(r, Object::Dict(dr))?;
            } else {
                acro.insert("DR", Object::Dict(dr));
            }
        }
    }
    if !added && !created {
        return Ok(());
    }
    write_form(doc, acro_value.as_ref(), acro)
}

/// Sets bit 1 of the form's `/SigFlags`, `SignaturesExist` (§12.7.3): the file has a signature
/// field. Bit 2, `AppendOnly`, is the signer's to set. The form must exist.
pub(super) fn signatures_exist(doc: &mut laminapdf_model::Document) -> Result<()> {
    or_sig_flags(doc, 1)
}

/// Sets the bits `bits` of the form's `/SigFlags` (§12.7.3: 1 `SignaturesExist`, 2
/// `AppendOnly`), keeping the others. The form must exist; nothing is written when the bits
/// are set already.
pub(crate) fn or_sig_flags(doc: &mut laminapdf_model::Document, bits: i64) -> Result<()> {
    let (held, form) = read_form(doc)?;
    let Some(mut acro) = form else { return Ok(()) };
    let flags = match acro.get("SigFlags") {
        Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_int()).unwrap_or(0),
        None => 0,
    };
    if flags & bits == bits {
        return Ok(());
    }
    acro.insert("SigFlags", Object::Integer(flags | bits));
    write_form(doc, held.as_ref(), acro)
}

/// Lists `child` under `parent`'s `/Kids`, or in the form's `/Fields` for a root field.
pub(super) fn link(doc: &mut laminapdf_model::Document, parent: Option<ObjRef>, child: ObjRef) -> Result<()> {
    let Some(parent) = parent else {
        return edit_list(doc, None, "Fields", |list| list.push(Object::Ref(child)));
    };
    let mut dict = object_dict(doc, parent)?.unwrap_or_default();
    if dict.get("Kids").is_none() {
        dict.insert("Kids", Object::Array(vec![Object::Ref(child)]));
        return Ok(doc.cos_mut().edit().set(parent, Object::Dict(dict))?);
    }
    edit_list(doc, Some(parent), "Kids", |list| list.push(Object::Ref(child)))
}

/// Changes the array that `holder`'s `key` entry holds (the form's dictionary for `None`),
/// wherever the array lives: in the entry or in an object it names. An entry that isn't an
/// array is left alone.
pub(super) fn edit_list(
    doc: &mut laminapdf_model::Document,
    holder: Option<ObjRef>,
    key: &str,
    f: impl FnOnce(&mut Vec<Object>),
) -> Result<()> {
    let acro_value = doc.catalog()?.get("AcroForm").cloned();
    let mut dict = match holder {
        Some(h) => object_dict(doc, h)?,
        None => match &acro_value {
            Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
            None => None,
        },
    }
    .unwrap_or_default();
    match dict.get(key).cloned() {
        Some(Object::Ref(array)) => {
            let mut items = match doc.cos_mut().edit().get(array)?.as_deref() {
                Some(Object::Array(items)) => items.clone(),
                _ => return Ok(()),
            };
            f(&mut items);
            return Ok(doc.cos_mut().edit().set(array, Object::Array(items))?);
        }
        Some(Object::Array(mut items)) => {
            f(&mut items);
            dict.insert(key, Object::Array(items));
        }
        _ => return Ok(()),
    }
    match (holder, acro_value) {
        (Some(h), _) => doc.cos_mut().edit().set(h, Object::Dict(dict))?,
        (None, Some(Object::Ref(r))) => doc.cos_mut().edit().set(r, Object::Dict(dict))?,
        (None, _) => {
            laminapdf_model::set_catalog_entry(&mut doc.cos_mut().edit(), "AcroForm", Some(Object::Dict(dict)))?;
        }
    }
    Ok(())
}

/// The field object's `/Parent`, when it has one.
pub(super) fn parent_of(doc: &laminapdf_model::Document, r: ObjRef) -> Result<Option<ObjRef>> {
    Ok(object_dict(doc, r)?.and_then(|d| d.get("Parent").and_then(Object::as_ref)))
}

/// Takes `child` out of its parent's `/Kids` (the form's `/Fields` for a root field); a parent
/// left with no kids is deleted in turn.
pub(super) fn drop_from_tree(doc: &mut laminapdf_model::Document, child: ObjRef, parent: Option<ObjRef>) -> Result<()> {
    let (mut child, mut parent) = (child, parent);
    loop {
        let (holder, key) = match parent {
            Some(p) => (Some(p), "Kids"),
            None => (None, "Fields"),
        };
        let mut empty = false;
        edit_list(doc, holder, key, |items| {
            items.retain(|i| i.as_ref() != Some(child));
            empty = items.is_empty();
        })?;
        let Some(p) = parent else { return Ok(()) };
        if !empty {
            return Ok(());
        }
        let above = parent_of(doc, p)?;
        doc.cos_mut().edit().delete(p)?;
        (child, parent) = (p, above);
    }
}
