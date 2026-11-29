//! [`DeleteField`]: a form field with its widgets, its `/CO` entry, its `Form` elements and the
//! parents it leaves without kids ([E9 plan §2.1]).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_cos::{ObjRef, Object};
use laminapdf_model::FieldId;
use serde::{Deserialize, Serialize};

use super::form_tree::edit_list;
use crate::annot::{every_annotation, object_dict, remove_annotations};
use crate::class::ModificationClass;
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::widgets::AuthoredField;
use crate::wire;

/// Deletes a form field: its widgets come off their pages' `/Annots`, its `/CO` entry goes, its
/// `Form` elements leave the structure tree (and the parent tree), and every parent field left
/// without kids is deleted too, up to the form's root. The field's name leaves the field lists of
/// `ResetForm` and `SubmitForm` actions and of `/Lock` dictionaries when other names remain in
/// them; what still names it (a list of only that name, a calculation that reads it) is in
/// [`Applied::names_still_used`](crate::Applied::names_still_used), and scripts of other kinds
/// are not looked at. A field that doesn't exist fails with
/// `unknown-field`. The file's earlier revisions keep the old field
/// ([`Applied::still_in_earlier_revisions`](crate::Applied::still_in_earlier_revisions)).
///
/// On the wire: `{ "op": "deleteField", "args": { "field": "f12.0" } }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct DeleteField {
    /// The field: a terminal field of the form, by its ID.
    #[serde(with = "wire::field_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub field: FieldId,
}

impl DeleteField {
    /// The op that deletes `field`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(field: FieldId) -> Self {
        Self { field }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let form = doc.form()?;
        let field = form
            .field(&self.field)
            .ok_or_else(|| Error::UnknownField(self.field.clone()))?;
        let objects: Vec<ObjRef> = std::iter::once(&field.id)
            .chain(&field.shared)
            .filter_map(|id| id.as_lamina_id().obj_ref())
            .collect();
        let widgets: Vec<_> = field.widgets.iter().map(|w| w.id.clone()).collect();
        let name = field.name.clone();
        // The planner reads the field's name from the document, which no longer has it after.
        let authored = AuthoredField::new(
            Some(field.id.clone()),
            vec![field.name.clone()],
            ModificationClass::Document,
        );
        // Where each field object hangs, read before anything goes.
        let mut parents = Vec::new();
        for r in &objects {
            parents.push((*r, parent_of(doc, *r)?));
        }
        let all = every_annotation(doc)?;
        let pages = remove_annotations(doc, &all, &widgets)?;
        for (r, parent) in parents {
            if !widgets.iter().any(|w| w.as_lamina_id().obj_ref() == Some(r)) {
                doc.cos_mut().edit().delete(r)?;
            }
            drop_from_tree(doc, r, parent)?;
            edit_list(doc, None, "CO", |items| items.retain(|i| i.as_ref() != Some(r)))?;
        }
        let names_still_used = super::mentions::clean(doc, &name, &objects)?;
        Ok(Effect {
            pages,
            removed: true,
            authored: vec![authored],
            names_still_used,
            ..Effect::default()
        })
    }
}

/// The field object's `/Parent`, when it has one.
fn parent_of(doc: &laminapdf_model::Document, r: ObjRef) -> Result<Option<ObjRef>> {
    Ok(object_dict(doc, r)?.and_then(|d| d.get("Parent").and_then(Object::as_ref)))
}

/// Takes `child` out of its parent's `/Kids` (the form's `/Fields` for a root field); a parent
/// left with no kids is deleted in turn.
fn drop_from_tree(doc: &mut laminapdf_model::Document, child: ObjRef, parent: Option<ObjRef>) -> Result<()> {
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
