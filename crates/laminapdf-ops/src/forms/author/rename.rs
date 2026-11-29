//! [`RenameField`]: a new fully qualified name for a form field, moving it under other parents
//! when its prefix changes ([E9 plan §2.1]).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_cos::Object;
use laminapdf_model::{FieldId, FieldKind};
use serde::{Deserialize, Serialize};

use super::build::empty_value;
use super::build::make_groups;
use super::create::text_object;
use super::edit::{field_object, materialize};
use super::form_tree::{drop_from_tree, link, parent_of};
use super::mentions::{Rewrite, clean};
use super::names::Place;
use crate::annot::object_dict;
use crate::class::ModificationClass;
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::widgets::AuthoredField;
use crate::wire;

/// Gives a form field a new fully qualified name ([E9 plan §2.1]). Its periods separate partial
/// names, so a new prefix moves the field under other parents: the existing non-terminal fields
/// on the path are reused, the missing ones created, and a parent the move leaves without kids is
/// deleted. The entries the field took from the fields above it (its type, flags, value,
/// default, text style and options, §12.7.4.1) are written into it first, so the move changes
/// none of them, and a parent that would give it a `/MaxLen` it hasn't fails `invalid-op`.
///
/// The field lists of `ResetForm` and `SubmitForm` actions and of unsigned signature fields'
/// `/Lock` dictionaries that name the old name now name the new one. What can't follow is in
/// [`Applied::names_still_used`](crate::Applied::names_still_used) (`field-name-still-used`): a
/// signed field's lock, which a rename must not change, and a calculation that reads the old
/// name. A name a field holds fails `field-name-taken`, an invalid one `field-name-invalid`.
///
/// On the wire: `{ "op": "renameField", "args": { "field": "f12.0", "name": "contact.email" } }`.
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct RenameField {
    /// The field: a terminal field of the form, by its ID.
    #[serde(with = "wire::field_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub field: FieldId,
    /// The new fully qualified name.
    pub name: String,
}

impl RenameField {
    /// The op that renames `field` to `name`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(field: FieldId, name: impl Into<String>) -> Self {
        Self {
            field,
            name: name.into(),
        }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let form = doc.form()?;
        let field = form
            .field(&self.field)
            .ok_or_else(|| Error::UnknownField(self.field.clone()))?;
        let old = field.name.clone();
        let authored = AuthoredField::new(
            Some(field.id.clone()),
            vec![old.clone(), self.name.clone()],
            ModificationClass::Document,
        );
        let pages = field.pages();
        if old == self.name {
            return Ok(Effect {
                pages,
                authored: vec![authored],
                ..Effect::default()
            });
        }
        if !field.shared.is_empty() {
            return Err(Error::InvalidOp(
                "other objects share this field's name: rename them together by deleting the extras",
            ));
        }
        // Everything is checked before anything is written.
        let place = Place::find(doc, &form, &self.name)?;
        let at = field_object(field)?;
        let old_parent = parent_of(doc, at)?;
        let same_parent = place.missing.is_empty() && place.parent == old_parent;
        let moves = !same_parent;
        if moves
            && field.kind == FieldKind::Text
            && place.inherits.iter().any(|k| k == "MaxLen")
            && field.max_len.is_none()
        {
            return Err(Error::InvalidOp(
                "a field above the new place sets /MaxLen, which the field would inherit",
            ));
        }
        let mut still_used = clean(doc, &old, &[], Rewrite::Name(&self.name))?;
        // A list that names a group the field leaves covered the field; it no longer does.
        for group in groups_left(&old, &self.name) {
            still_used.extend(clean(doc, &group, &[], Rewrite::Keep)?);
        }
        // Read after the lists were rewritten, which may have changed the field's own dictionary.
        let mut dict = object_dict(doc, at)?.ok_or_else(|| Error::UnknownField(self.field.clone()))?;
        dict.insert("T", text_object(&place.leaf));
        if moves {
            materialize(doc, field, &mut dict)?;
            // What the new parents set that the field would take is written into it, with the
            // value it has now.
            for key in ["Q", "V", "DV", "Ff", "DA"] {
                let given = place.inherits.iter().any(|k| k == key);
                if !given || dict.get(key).is_some() {
                    continue;
                }
                let value = match key {
                    "Q" => Some(Object::Integer(i64::from(field.quadding))),
                    "Ff" => Some(Object::Integer(i64::from(field.flags.0))),
                    "DA" => field.default_appearance.as_deref().map(text_object),
                    _ if field.takes_value() => Some(empty_value(field.kind)),
                    _ => None,
                };
                if let Some(value) = value {
                    dict.insert(key, value);
                }
            }
            let parent = make_groups(doc, &place)?;
            match parent {
                Some(p) => {
                    dict.insert("Parent", Object::Ref(p));
                }
                None => {
                    dict.remove("Parent");
                }
            }
            doc.cos_mut().edit().set(at, Object::Dict(dict))?;
            link(doc, parent, at)?;
            drop_from_tree(doc, at, old_parent)?;
        } else {
            doc.cos_mut().edit().set(at, Object::Dict(dict))?;
        }
        Ok(Effect {
            pages,
            authored: vec![authored],
            names_still_used: still_used,
            ..Effect::default()
        })
    }
}

/// The groups `old` is in that `new` isn't: each proper prefix of `old` (whole partial names) that
/// doesn't also start `new`.
fn groups_left(old: &str, new: &str) -> Vec<String> {
    let parts: Vec<&str> = old.split('.').collect();
    (1..parts.len())
        .map(|n| parts.iter().take(n).copied().collect::<Vec<_>>().join("."))
        .filter(|group| {
            !new.strip_prefix(group.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .collect()
}
