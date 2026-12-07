//! [`UpdateFieldDef`]: the label, flags, text style, options, maximum length, default value,
//! caption, action and printing of a form field ([E9 plan §2.1]), with the widgets drawn again for every
//! change that shows.
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_model::{AnnotFlags, FieldFlags, FieldId, FieldKind, FieldValue, Form, TerminalField};
use serde::{Deserialize, Serialize};

use super::build::{action_dict, da_string, font_resource, opt_items, pdfa_claimed};
use super::create::text_object;
use super::edit::{edit_dict, field_object, inherited, set_mk, value_object, widget_objects};
use super::form_tree::ensure_form;
use super::signature::{Entry, LockSpec, Owned, SeedValue, check_certification, release, write_lock, write_seed};
use super::spec::{ButtonAction, FieldOption, FieldTextStyle};
use crate::annot::{Appearances, StandardFamily, object_dict};
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::forms::appearance::Redraw;
use crate::op::Effect;
use crate::wire;

/// The `/Ff` bits that make a field's kind: they can't be changed.
const KIND_BITS: u32 = FieldFlags::RADIO | FieldFlags::PUSHBUTTON | FieldFlags::COMBO;
/// The bits every kind of field may set.
const COMMON: u32 = FieldFlags::READ_ONLY | FieldFlags::REQUIRED | FieldFlags::NO_EXPORT;

/// Changes the definition of a form field ([E9 plan §2.1]): each entry that is present is
/// written, and `null` removes the entries that can be removed. The widgets are drawn again for
/// every change that shows (the style, the options, the maximum length, the caption, and the flags
/// that change how text is drawn). A signature field takes only a `tooltip`, `print`, `lock` and
/// `seed` here.
///
/// - `tooltip` is `/TU`.
/// - `flags` is the field's whole `/Ff` but the bits that make its kind (radio, push button,
///   combo), which it must not give: read-only, required, no export and the bits of its kind
///   (multi-line, password, comb and the like for text, edit for a combo box, multi-select for a
///   list box, no-toggle-to-off for radio buttons). A bit the kind doesn't have, or a comb with a
///   multi-line, password or file-select flag or no maximum length, fails `invalid-op`.
/// - `text_style` is `/DA`'s font, size and colour, and `/Q`; text, choice and push button fields
///   only.
/// - `options` is a combo box's or list box's `/Opt`. A value or default that names an option
///   the new list lacks fails `field-value-invalid`, except for an editable combo box.
/// - `max_len` is a text field's `/MaxLen`; a value longer than it fails `field-value-invalid`.
///   `null` can't remove one a field above it sets.
/// - `default_value` is `/DV`, read against the field as [`CreateField`](crate::CreateField)'s
///   values are.
/// - `lock` and `seed` are a signature field's `/Lock` and `/SV` (a field of another kind fails
///   `invalid-op`); `null` removes the entry.
/// - `caption` and `action` are a push button's text (`/MK /CA`) and `/A` (`ResetForm` is refused
///   in a file that claims PDF/A, `pdfa-field-actions`).
/// - `print` sets or clears the Print flag of each of the field's widgets (`/F` bit 3, §12.5.3,
///   Table 167), for a field of any kind: false hides the field when the page is printed. PDF/A
///   wants every widget printed, so clearing it in a file that claims PDF/A is reported as
///   `pdfa-annot-flags`, not refused.
///
/// On the wire: `{ "op": "updateFieldDef", "args": { "field": "f12.0", "tooltip": "Email",
/// "maxLen": null } }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct UpdateFieldDef {
    /// The field: a terminal field of the form, by its ID.
    #[serde(with = "wire::field_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub field: FieldId,
    /// `/TU`: the name a screen reader says; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string | null"))]
    pub tooltip: Option<Option<String>>,
    /// `/Ff`, but the bits that make the field's kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub flags: Option<u32>,
    /// `/DA` and `/Q`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub text_style: Option<FieldTextStyle>,
    /// A choice field's `/Opt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub options: Option<Vec<FieldOption>>,
    /// `/MaxLen`; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "number | null"))]
    pub max_len: Option<Option<u32>>,
    /// `/DV`; `null` removes it.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::field_value::double")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "FieldValue | null"))]
    pub default_value: Option<Option<FieldValue>>,
    /// A push button's text; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string | null"))]
    pub caption: Option<Option<String>>,
    /// A push button's `/A`; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "ButtonAction | null"))]
    pub action: Option<Option<ButtonAction>>,
    /// A signature field's `/Lock`; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "LockSpec | null"))]
    pub lock: Option<Option<LockSpec>>,
    /// A signature field's `/SV`; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "SeedValue | null"))]
    pub seed: Option<Option<SeedValue>>,
    /// Whether the widgets print (`/F`'s Print flag).
    ///
    /// Added in 0.10.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub print: Option<bool>,
}

impl UpdateFieldDef {
    /// An op that changes nothing yet of `field`; the `with_` methods add what it changes.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(field: FieldId) -> Self {
        Self {
            field,
            tooltip: None,
            flags: None,
            text_style: None,
            options: None,
            max_len: None,
            default_value: None,
            caption: None,
            action: None,
            lock: None,
            seed: None,
            print: None,
        }
    }

    /// The same op setting `/TU`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(Some(tooltip.into()));
        self
    }

    /// The same op setting `/Ff` (but the bits of the field's kind).
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_flags(mut self, flags: u32) -> Self {
        self.flags = Some(flags);
        self
    }

    /// The same op setting `/DA` and `/Q`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_style(mut self, style: FieldTextStyle) -> Self {
        self.text_style = Some(style);
        self
    }

    /// The same op setting a choice field's options.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_options(mut self, options: Vec<FieldOption>) -> Self {
        self.options = Some(options);
        self
    }

    /// The same op setting `/MaxLen`, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_max_len(mut self, max_len: Option<u32>) -> Self {
        self.max_len = Some(max_len);
        self
    }

    /// The same op setting `/DV`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_default_value(mut self, value: FieldValue) -> Self {
        self.default_value = Some(Some(value));
        self
    }

    /// The same op setting a push button's caption.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_caption(mut self, caption: impl Into<String>) -> Self {
        self.caption = Some(Some(caption.into()));
        self
    }

    /// The same op setting a push button's action, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_action(mut self, action: Option<ButtonAction>) -> Self {
        self.action = Some(action);
        self
    }

    /// The same op setting a signature field's `/Lock`, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_lock(mut self, lock: Option<LockSpec>) -> Self {
        self.lock = Some(lock);
        self
    }

    /// The same op setting a signature field's `/SV`, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_seed(mut self, seed: Option<SeedValue>) -> Self {
        self.seed = Some(seed);
        self
    }

    /// The same op setting whether the widgets print.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub const fn with_print(mut self, print: bool) -> Self {
        self.print = Some(print);
        self
    }

    /// Whether any entry a signature field takes no change of is set.
    const fn changes_more_than_a_signature_has(&self) -> bool {
        self.flags.is_some()
            || self.text_style.is_some()
            || self.options.is_some()
            || self.max_len.is_some()
            || self.default_value.is_some()
            || self.caption.is_some()
            || self.action.is_some()
    }

    /// Whether what the widgets show changes.
    const fn redraws(&self) -> bool {
        self.flags.is_some()
            || self.text_style.is_some()
            || self.options.is_some()
            || self.max_len.is_some()
            || self.caption.is_some()
    }

    /// The `/Ff` bits a field of `kind` may set besides the ones that make the kind.
    const fn allowed(kind: FieldKind) -> u32 {
        COMMON
            | match kind {
                FieldKind::Text => {
                    FieldFlags::MULTILINE
                        | FieldFlags::PASSWORD
                        | FieldFlags::FILE_SELECT
                        | FieldFlags::DO_NOT_SPELL_CHECK
                        | FieldFlags::DO_NOT_SCROLL
                        | FieldFlags::COMB
                }
                FieldKind::ComboBox => {
                    FieldFlags::EDIT
                        | FieldFlags::SORT
                        | FieldFlags::DO_NOT_SPELL_CHECK
                        | FieldFlags::COMMIT_ON_SEL_CHANGE
                }
                FieldKind::ListBox => FieldFlags::SORT | FieldFlags::MULTI_SELECT | FieldFlags::COMMIT_ON_SEL_CHANGE,
                FieldKind::RadioGroup => FieldFlags::NO_TOGGLE_TO_OFF | FieldFlags::RADIOS_IN_UNISON,
                _ => 0,
            }
    }

    /// Refuses what doesn't fit the field's kind, before anything is written.
    fn check(&self, doc: &laminapdf_model::Document, form: &Form, field: &TerminalField, pdfa: bool) -> Result<()> {
        let invalid = |why: &'static str| Err(Error::InvalidOp(why));
        let kind = field.kind;
        if kind == FieldKind::Signature {
            if self.changes_more_than_a_signature_has() {
                return Err(Error::FieldIsSignature(field.id.clone()));
            }
            self.lock.iter().flatten().try_for_each(LockSpec::check)?;
            self.seed.iter().flatten().try_for_each(SeedValue::check)?;
            return check_certification(doc, form, self.seed.as_ref().and_then(Option::as_ref));
        }
        if self.lock.is_some() || self.seed.is_some() {
            return invalid("only signature fields have a lock and seed values");
        }
        let choice = matches!(kind, FieldKind::ComboBox | FieldKind::ListBox);
        if self.options.is_some() && !choice {
            return invalid("only combo boxes and list boxes have options");
        }
        if self.max_len.is_some() && kind != FieldKind::Text {
            return invalid("only text fields have a maximum length");
        }
        if (self.caption.is_some() || self.action.is_some()) && kind != FieldKind::PushButton {
            return invalid("only push buttons have a caption and an action");
        }
        if self.default_value.is_some() && !field.takes_value() {
            return invalid("a push button has no value");
        }
        if let Some(style) = &self.text_style {
            if !style.is_valid() {
                return invalid("the text size is out of range");
            }
            if !matches!(
                kind,
                FieldKind::Text | FieldKind::ComboBox | FieldKind::ListBox | FieldKind::PushButton
            ) {
                return invalid("check boxes and radio buttons have no text style");
            }
        }
        if let Some(Some(action)) = &self.action {
            action.check()?;
            if pdfa && matches!(action, ButtonAction::ResetForm { .. }) {
                return Err(Error::PdfaFieldActions);
            }
        }
        if let Some(flags) = self.flags {
            if flags & KIND_BITS != 0 {
                return invalid("the kind's own flags (radio, push button, combo) can't be given");
            }
            if flags & !Self::allowed(kind) != 0 {
                return invalid("the flags include a bit this kind of field doesn't have");
            }
            if flags & FieldFlags::COMB != 0 {
                if flags & (FieldFlags::MULTILINE | FieldFlags::PASSWORD | FieldFlags::FILE_SELECT) != 0 {
                    return invalid("a comb field can't be multi-line, a password or a file select");
                }
                if self.max_len.unwrap_or(field.max_len).is_none_or(|n| n == 0) {
                    return invalid("a comb field needs a maximum length");
                }
            }
        } else if self.max_len == Some(None) && field.flags.has(FieldFlags::COMB) {
            return invalid("a comb field needs a maximum length");
        }
        Ok(())
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
    ) -> Result<Effect> {
        let form = doc.form()?;
        let field = form
            .field(&self.field)
            .ok_or_else(|| Error::UnknownField(self.field.clone()))?;
        self.check(doc, &form, field, pdfa_claimed(doc)?)?;
        let at = field_object(field)?;
        let widgets = widget_objects(field);
        let options: Vec<(String, String)> = match &self.options {
            Some(options) => options
                .iter()
                .map(|o| (o.export.clone(), o.display.clone().unwrap_or_else(|| o.export.clone())))
                .collect(),
            None => field
                .options
                .iter()
                .map(|o| (o.export.clone(), o.display.clone()))
                .collect(),
        };
        let max_len = self.max_len.unwrap_or(field.max_len);
        let new_flags = self.flags.map(|f| f | (field.flags.0 & KIND_BITS));
        let mut effective = field.clone();
        effective.flags = FieldFlags(new_flags.unwrap_or(field.flags.0));
        // Everything the new entries must agree with is checked before anything is written.
        if self.options.is_some() || self.max_len.is_some() || self.flags.is_some() {
            // A stored value the field already held against its rules (an over-long text, a
            // choice its options lack) is left alone: only a change that makes one invalid is
            // refused.
            let was: Vec<(String, String)> = field
                .options
                .iter()
                .map(|o| (o.export.clone(), o.display.clone()))
                .collect();
            for value in [&field.value, &field.default_value].into_iter().flatten() {
                let held = value_object(field, &was, field.max_len, value).is_ok();
                let now = value_object(&effective, &options, max_len, value);
                if held {
                    now?;
                }
            }
        }
        let default = match &self.default_value {
            Some(Some(v)) => Some(value_object(&effective, &options, max_len, v)?.map(|(object, _)| object)),
            Some(None) => Some(None),
            None => None,
        };
        if (self.max_len == Some(None) && inherited(doc, at, "MaxLen")?)
            || (self.default_value == Some(None) && inherited(doc, at, "DV")?)
        {
            return Err(Error::InvalidOp(
                "a field above this one sets the entry, which the field would inherit: set it here instead",
            ));
        }
        if let Some(style) = &self.text_style {
            ensure_form(doc, &[font_resource(style.family.unwrap_or(StandardFamily::Helvetica))])?;
        }
        let reselects = self.options.is_some() || self.flags.is_some();
        let selected = match &field.value {
            Some(value) if field.kind == FieldKind::ListBox && reselects => {
                value_object(&effective, &options, max_len, value)
                    .ok()
                    .flatten()
                    .map(|(_, selected)| selected)
            }
            _ => None,
        };
        edit_dict(doc, at, |d| {
            self.write_field(d, field.kind, new_flags, &options, default, selected);
        })?;
        self.write_lock_and_seed(doc, at)?;
        if self.text_style.is_some() {
            // A kid widget's own `/DA` would keep the old style.
            for w in widgets.iter().filter(|w| **w != at) {
                edit_dict(doc, *w, |d| {
                    d.remove("DA");
                })?;
            }
        }
        self.write_widgets(doc, &widgets)?;
        if self.redraws() {
            let form = doc.form()?;
            if let Some(field) = form.field(&self.field) {
                let behaviour = doc.field_behaviour(field)?;
                if let Some(redraw) = Redraw::fresh(doc, field, &behaviour, None, appearances, blobs)? {
                    redraw.write(doc, &[], appearances, blobs)?;
                }
            }
        }
        let pages = field.pages();
        Ok(Effect {
            pages,
            ..Effect::default()
        })
    }

    /// Writes the Print flag into each widget of a field of any kind, and a push button's caption
    /// and action into its widgets.
    fn write_widgets(&self, doc: &mut laminapdf_model::Document, widgets: &[ObjRef]) -> Result<()> {
        for w in widgets {
            if let Some(print) = self.print {
                let was = match object_dict(doc, *w)?.and_then(|d| d.get("F").cloned()) {
                    Some(f) => tolerant(doc.deref(&f))?.and_then(|o| whole(&o)).unwrap_or(0),
                    None => 0,
                };
                let bit = i64::from(AnnotFlags::PRINT);
                let flags = if print { was | bit } else { was & !bit };
                if flags != was {
                    edit_dict(doc, *w, |d| {
                        d.insert("F", Object::Integer(flags));
                    })?;
                }
            }
            if let Some(caption) = &self.caption {
                set_mk(doc, *w, "CA", caption.as_deref().map(text_object).as_ref())?;
            }
            if let Some(action) = &self.action {
                edit_dict(doc, *w, |d| match action {
                    Some(a) => {
                        d.insert("A", Object::Dict(action_dict(a)));
                    }
                    None => {
                        d.remove("A");
                    }
                })?;
            }
        }
        Ok(())
    }

    /// Writes `/Lock` and `/SV`, which are objects of their own: an object the field owns is
    /// written over (or freed, for a removal), any other is left alone.
    fn write_lock_and_seed(&self, doc: &mut laminapdf_model::Document, at: ObjRef) -> Result<()> {
        if self.lock.is_none() && self.seed.is_none() {
            return Ok(());
        }
        // What the field owns is found once, before anything is written or freed.
        let owned = Owned::of(doc, at)?;
        // Each entry is set to an object, or removed for `None`.
        let mut entries: Vec<(&str, Option<Object>)> = Vec::new();
        if let Some(lock) = &self.lock {
            let written = match lock {
                Some(l) => Some(write_lock(doc, &owned, l)?),
                None => release(doc, &owned, Entry::Lock).map(|()| None)?,
            };
            entries.push(("Lock", written));
        }
        if let Some(seed) = &self.seed {
            let written = match seed {
                Some(sv) => Some(write_seed(doc, &owned, sv)?),
                None => release(doc, &owned, Entry::Seed).map(|()| None)?,
            };
            entries.push(("SV", written));
        }
        edit_dict(doc, at, |d| {
            for (key, object) in entries {
                match object {
                    Some(object) => {
                        d.insert(key, object);
                    }
                    None => {
                        d.remove(key);
                    }
                }
            }
        })
    }

    /// Writes the entries of the field's own dictionary; `default` is absent to leave `/DV`, `None`
    /// to remove it, an object to set it.
    #[expect(clippy::option_option, reason = "absent, removed and set are three cases")]
    fn write_field(
        &self,
        d: &mut Dict,
        kind: FieldKind,
        flags: Option<u32>,
        options: &[(String, String)],
        default: Option<Option<Object>>,
        selected: Option<Vec<usize>>,
    ) {
        match &self.tooltip {
            Some(Some(tip)) => {
                d.insert("TU", text_object(tip));
            }
            Some(None) => {
                d.remove("TU");
            }
            None => {}
        }
        if let Some(flags) = flags {
            d.insert("Ff", Object::Integer(i64::from(flags)));
        }
        if let Some(style) = &self.text_style {
            d.insert("DA", text_object(&da_string(false, style)));
            if kind != FieldKind::PushButton {
                d.insert("Q", Object::Integer(style.quadding()));
            }
        }
        if self.options.is_some() {
            d.insert("Opt", Object::Array(opt_items(options)));
        }
        if kind == FieldKind::ListBox && (self.options.is_some() || flags.is_some()) {
            let mut chosen = selected.unwrap_or_default();
            chosen.sort_unstable();
            if chosen.is_empty() {
                d.remove("I");
            } else {
                d.insert(
                    "I",
                    Object::Array(
                        chosen
                            .into_iter()
                            .filter_map(|i| i64::try_from(i).ok().map(Object::Integer))
                            .collect(),
                    ),
                );
            }
        }
        match self.max_len {
            Some(Some(n)) => {
                d.insert("MaxLen", Object::Integer(i64::from(n)));
            }
            Some(None) => {
                d.remove("MaxLen");
            }
            None => {}
        }
        match default {
            Some(Some(v)) => {
                d.insert("DV", v);
            }
            Some(None) => {
                d.remove("DV");
            }
            None => {}
        }
    }
}

/// A flags number as written: an integer, or a real with no fraction, which some writers store, so
/// changing one flag keeps the others.
#[expect(clippy::cast_possible_truncation, reason = "the value is whole and within 32 bits")]
fn whole(value: &Object) -> Option<i64> {
    value.as_int().or_else(|| {
        value
            .as_f64()
            .filter(|r| r.fract() == 0.0 && r.abs() <= f64::from(u32::MAX))
            .map(|r| r as i64)
    })
}

#[cfg(test)]
mod tests {
    use super::{Object, whole};

    #[test]
    fn a_flags_real_with_no_fraction_keeps_its_flags() {
        // Print and Locked written as a real: changing Print must not drop Locked.
        assert_eq!(whole(&Object::Real(132.0)), Some(132));
    }

    #[test]
    fn a_flags_real_with_a_fraction_counts_as_no_flags() {
        assert_eq!(whole(&Object::Real(4.5)), None);
    }
}
