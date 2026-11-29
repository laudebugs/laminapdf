//! Where a new field goes in the field tree: the existing non-terminal fields its name's path
//! reuses, the ones it creates, and the names it may not take (ISO 32000-2 §12.7.4.2).

use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_model::{Form, partial_names};

use crate::annot::object_dict;
use crate::error::{Error, Result};

/// Where [`CreateField`](crate::CreateField) puts the field.
#[derive(Debug)]
pub(super) struct Place {
    /// The deepest existing non-terminal field on the path; `None` for the form's root.
    pub(super) parent: Option<ObjRef>,
    /// The partial names of the non-terminal fields to create below it, outermost first.
    pub(super) missing: Vec<String>,
    /// The terminal field's own partial name.
    pub(super) leaf: String,
    /// The inheritable entries (`/Q`, `/MaxLen`, `/V`, `/DV`) the existing parents above it hold.
    pub(super) inherits: Vec<String>,
}

impl Place {
    /// Finds the place for the field `name`.
    ///
    /// # Errors
    /// `field-name-invalid` for a name that can't name a field, including one below a terminal
    /// field; `field-name-taken` for one a field holds.
    pub(super) fn find(doc: &laminapdf_model::Document, form: &Form, name: &str) -> Result<Self> {
        let parts = partial_names(name).map_err(|fault| Error::FieldNameInvalid(fault.reason()))?;
        if form.field_named(name).is_some() {
            return Err(Error::FieldNameTaken(name.to_owned()));
        }
        // A name below a field that has widgets: that field is a leaf.
        let mut prefix = String::new();
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            if form.field_named(&prefix).is_some() {
                return Err(Error::FieldNameInvalid("the name is below a field that has widgets"));
            }
        }
        let terminal: Vec<ObjRef> = form
            .fields
            .iter()
            .flat_map(|f| std::iter::once(&f.id).chain(&f.shared))
            .filter_map(|id| id.as_lamina_id().obj_ref())
            .collect();
        let mut parent: Option<ObjRef> = None;
        let mut level = root_fields(doc)?;
        let mut inherits: Vec<String> = Vec::new();
        // The form's own `/Q` is what a field without one takes.
        if super::super::appearance::acro_form(doc)?.is_some_and(|a| a.get_int("Q").is_some_and(|q| q != 0)) {
            inherits.push("Q".to_owned());
        }
        let mut rest = parts.as_slice();
        while let Some((part, below)) = rest.split_first() {
            let Some(found) = find_named(doc, &level, part)? else {
                break;
            };
            if below.is_empty() || terminal.contains(&found) {
                // The last partial name is held by a non-terminal field, or an earlier one by a
                // terminal field the form's view didn't name.
                return Err(if below.is_empty() {
                    Error::FieldNameTaken(name.to_owned())
                } else {
                    Error::FieldNameInvalid("the name is below a field that has widgets")
                });
            }
            parent = Some(found);
            let dict = object_dict(doc, found)?.unwrap_or_default();
            for key in ["Q", "MaxLen", "V", "DV", "Ff", "DA"] {
                if dict.get(key).is_some() && !inherits.iter().any(|k| k == key) {
                    inherits.push(key.to_owned());
                }
            }
            level = kids(doc, &dict)?;
            rest = below;
        }
        let (leaf, missing) = rest.split_last().map_or_else(
            || (String::new(), Vec::new()),
            |(leaf, missing)| ((*leaf).to_owned(), missing.iter().map(|m| (*m).to_owned()).collect()),
        );
        Ok(Self {
            parent,
            missing,
            leaf,
            inherits,
        })
    }
}

/// The entries of `/AcroForm /Fields`.
fn root_fields(doc: &laminapdf_model::Document) -> Result<Vec<Object>> {
    let Some(acro) = super::super::appearance::acro_form(doc)? else {
        return Ok(Vec::new());
    };
    array_of(doc, acro.get("Fields"))
}

/// The entries of `dict`'s `/Kids`.
fn kids(doc: &laminapdf_model::Document, dict: &Dict) -> Result<Vec<Object>> {
    array_of(doc, dict.get("Kids"))
}

fn array_of(doc: &laminapdf_model::Document, value: Option<&Object>) -> Result<Vec<Object>> {
    let Some(value) = value else { return Ok(Vec::new()) };
    Ok(tolerant(doc.deref(value))?
        .and_then(|o| o.as_array().map(<[Object]>::to_vec))
        .unwrap_or_default())
}

/// The field among `level` whose `/T` is `name`.
fn find_named(doc: &laminapdf_model::Document, level: &[Object], name: &str) -> Result<Option<ObjRef>> {
    for item in level {
        let Object::Ref(r) = item else { continue };
        let Some(dict) = object_dict(doc, *r)? else { continue };
        if let Some(Object::String(t)) = dict.get("T")
            && laminapdf_syntax::text::decode_text_string(&t.bytes) == name
        {
            return Ok(Some(*r));
        }
    }
    Ok(None)
}
