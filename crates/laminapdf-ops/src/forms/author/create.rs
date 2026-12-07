//! [`CreateField`]: a new form field with its widgets, `/DA`, `/DR` and appearances, under a
//! unique fully qualified name ([E9 plan §2.1]).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{AnnotId, FieldFlags, FieldId, FieldKind, FieldValue};
use serde::{Deserialize, Serialize};

use super::behaviour::{FormatSpec, SetFieldBehaviour};
use super::signature::{LockSpec, SeedValue, check_certification};
use super::spec::{ButtonAction, FieldSpec, FieldTextStyle, WidgetSpec};
use super::{build, draw, names};
use crate::annot::Appearances;
use crate::blob::{BlobId, BlobStore};
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::wire;

/// Creates a form field of any kind, with its widgets, `/DA`, `/DR` and
/// appearances ([E9 plan §2.1]), and lists it in `/AcroForm /Fields`, creating `/AcroForm` when
/// the file has none (with a default `/DA` and a `/DR` of Helvetica and `ZapfDingbats`; never
/// `/NeedAppearances`).
///
/// `name` is a fully qualified name: its periods separate partial names, so the op reuses each
/// existing non-terminal field on the path and creates the missing ones. A name that a field
/// holds fails with `field-name-taken`; an empty partial name, a control character, or a name
/// below a field that has widgets fails with `field-name-invalid`.
///
/// A field with one widget is written merged with it, as Acrobat writes single fields; a radio
/// group is a parent with one kid widget per option. A check box's or radio button's on-state is
/// named for its widget's export value when that is a plain name, else for the widget's place
/// (`/Opt` then holds the values, §12.7.5.2.4). Every widget gets its normal appearances through
/// the document's [`Appearances`], the push button's caption and a choice field's value too: a
/// document without a generator fails with `appearance-unavailable`, and one opened in the base
/// WebAssembly module with `appearance-needs-text` where the text needs layout. A push button's
/// `ResetForm` action on a file that claims PDF/A fails with `pdfa-field-actions` (ISO 19005-2
/// §6.6.1).
///
/// A `format` gives a text field or combo box how it shows its value, as
/// [`SetFieldBehaviour`] writes it, in the same op: a date field is one step. A format on another
/// kind fails with `invalid-op`, and on a file that claims PDF/A with `pdfa-field-actions`.
///
/// The new field's ID is in [`Applied::created_fields`](crate::Applied::created_fields), its
/// widgets' in [`Applied::created_annotations`](crate::Applied::created_annotations). With
/// `tagged` not set to `false`, in a tagged file, each widget joins the structure tree as a `Form` element
/// holding an object reference to it (ISO 14289-1 §7.18.4); a file that claims PDF/UA-1 warns
/// `field-label-missing` for a field without a `tooltip`.
///
/// A signature field ([`FieldSpec::Signature`]) has one widget, whose rectangle may have no size
/// (an invisible signature), no flags and no value. It is written with `/FT /Sig`, an empty box as
/// its appearance when it is visible, `/Lock` and `/SV` as objects of their own, and sets
/// `/SigFlags` bit 1 in the form. A certification in its lock or seed values (`/P`, `/MDP`) fails
/// `invalid-op` in a file that is certified or signed. An invisible one at the root of the form
/// (a name without a period) is class `Signature` ([`Op::class`](crate::Op::class)), which a
/// certification at P2 or P3 allows; every other `CreateField` is `Document`, a visible signature
/// field included, because pyHanko refuses a new visible one after a certification (E9 plan §10).
///
/// On the wire: `{ "op": "createField", "args": { "name": "email", "kind": { "type": "text" },
/// "widgets": [{ "page": "p3.0", "rect": { "x0": 72, "y0": 600, "x1": 300, "y1": 620 } }],
/// "tooltip": "Email address" } }`.
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct CreateField {
    /// The fully qualified name.
    pub name: String,
    /// The kind of field.
    pub kind: FieldSpec,
    /// Its widgets: at least one, and a radio group's one per option.
    pub widgets: Vec<WidgetSpec>,
    /// `/TU`: the name a screen reader says, and other viewers show as a tooltip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub tooltip: Option<String>,
    /// Extra `/Ff` bits besides the ones the kind sets: [`FieldFlags`]'s constants.
    #[serde(default, skip_serializing_if = "super::spec::is_zero")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub flags: u32,
    /// `/DA`'s font, size and colour, and `/Q`.
    #[serde(default, skip_serializing_if = "is_default")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub appearance: FieldTextStyle,
    /// `/DV`: what resetting the form gives the field.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::field_value::opt")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "FieldValue"))]
    pub default_value: Option<FieldValue>,
    /// `/V`: the value the field starts with.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::field_value::opt")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "FieldValue"))]
    pub value: Option<FieldValue>,
    /// Whether to tag the widgets when the file has a structure tree: when absent, they are
    /// tagged; `false` opts out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub tagged: Option<bool>,
    /// Fonts by their bytes' IDs for characters the standard 14 faces lack, tried in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string[]"))]
    pub fonts: Vec<BlobId>,
    /// How a text field or combo box shows its value (`F` and `K`), as
    /// [`SetFieldBehaviour::format`] sets it.
    ///
    /// Added in 0.10.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub format: Option<FormatSpec>,
}

fn is_default(style: &FieldTextStyle) -> bool {
    *style == FieldTextStyle::default()
}

impl CreateField {
    /// The op that creates a field called `name` of `kind` with `widgets`, no tooltip, flags or
    /// value, and the default text style.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(name: impl Into<String>, kind: FieldSpec, widgets: Vec<WidgetSpec>) -> Self {
        Self {
            name: name.into(),
            kind,
            widgets,
            tooltip: None,
            flags: 0,
            appearance: FieldTextStyle::default(),
            default_value: None,
            value: None,
            tagged: None,
            fonts: Vec::new(),
            format: None,
        }
    }

    /// The same op giving the field `format`, as [`SetFieldBehaviour::with_format`] would.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub fn with_format(mut self, format: FormatSpec) -> Self {
        self.format = Some(format);
        self
    }

    /// The same op with `tooltip` as the field's `/TU`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// The same op with `value` as the field's starting value.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_value(mut self, value: FieldValue) -> Self {
        self.value = Some(value);
        self
    }

    /// The same op with extra `/Ff` bits.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_flags(mut self, flags: u32) -> Self {
        self.flags = flags;
        self
    }

    /// The same op with `style` for `/DA` and `/Q`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_style(mut self, style: FieldTextStyle) -> Self {
        self.appearance = style;
        self
    }

    /// The same op tagging its widgets in a tagged file, which is what it does unless told
    /// otherwise.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn tagged(mut self) -> Self {
        self.tagged = Some(true);
        self
    }

    /// The same op leaving its widgets out of the structure tree.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn untagged(mut self) -> Self {
        self.tagged = Some(false);
        self
    }

    /// The kind of field the spec makes.
    pub(crate) const fn field_kind(&self) -> FieldKind {
        match self.kind {
            FieldSpec::Text { .. } => FieldKind::Text,
            FieldSpec::CheckBox => FieldKind::CheckBox,
            FieldSpec::RadioGroup { .. } => FieldKind::RadioGroup,
            FieldSpec::ComboBox { .. } => FieldKind::ComboBox,
            FieldSpec::ListBox { .. } => FieldKind::ListBox,
            FieldSpec::PushButton { .. } => FieldKind::PushButton,
            FieldSpec::Signature { .. } => FieldKind::Signature,
        }
    }

    /// Whether the spec makes a signature field.
    pub(crate) const fn is_signature(&self) -> bool {
        matches!(self.kind, FieldSpec::Signature { .. })
    }

    /// Whether the spec makes a signature field whose widget has no size, at the root of the
    /// form: an invisible signature, which a certification that allows signing lets through.
    /// A name with a period goes under a parent, which may be an existing field whose `/Kids` the
    /// op would change, so it counts as any other new field (pyHanko's rule is a field at the
    /// root of the form hierarchy).
    pub(crate) fn is_invisible_signature(&self) -> bool {
        self.is_signature() && !self.name.contains('.') && matches!(self.widgets.as_slice(), [w] if w.is_zero_size())
    }

    /// The `/Ff` bits: the kind's and the extra ones.
    pub(crate) fn field_flags(&self) -> u32 {
        let own = match &self.kind {
            FieldSpec::Text { comb, .. } => {
                if *comb {
                    FieldFlags::COMB
                } else {
                    0
                }
            }
            FieldSpec::CheckBox | FieldSpec::Signature { .. } => 0,
            FieldSpec::RadioGroup { toggle_off } => {
                FieldFlags::RADIO | if *toggle_off { 0 } else { FieldFlags::NO_TOGGLE_TO_OFF }
            }
            FieldSpec::ComboBox { editable, .. } => FieldFlags::COMBO | if *editable { FieldFlags::EDIT } else { 0 },
            FieldSpec::ListBox { multi_select, .. } => {
                if *multi_select {
                    FieldFlags::MULTI_SELECT
                } else {
                    0
                }
            }
            FieldSpec::PushButton { .. } => FieldFlags::PUSHBUTTON,
        };
        own | self.flags
    }

    /// Refuses extra flags that contradict the kind: the bits the kind sets itself, the text
    /// flags on another kind, and a comb with a multi-line, password or file-select field
    /// (§12.7.5.3).
    fn check_flags(&self) -> Result<()> {
        const OWN: u32 = FieldFlags::RADIO
            | FieldFlags::PUSHBUTTON
            | FieldFlags::COMBO
            | FieldFlags::EDIT
            | FieldFlags::MULTI_SELECT
            | FieldFlags::COMB;
        const TEXT_ONLY: u32 =
            FieldFlags::MULTILINE | FieldFlags::PASSWORD | FieldFlags::FILE_SELECT | FieldFlags::DO_NOT_SCROLL;
        let flags = self.flags;
        if self.is_signature() && flags != 0 {
            return Err(Error::InvalidOp("a signature field takes no flags here"));
        }
        if flags & OWN != 0 {
            return Err(Error::InvalidOp(
                "the kind sets its own flags (radio, push button, combo, edit, multi-select, comb): leave them out",
            ));
        }
        let text = self.field_kind() == FieldKind::Text;
        if !text && flags & TEXT_ONLY != 0 {
            return Err(Error::InvalidOp(
                "multi-line, password, file select and do-not-scroll are flags of text fields",
            ));
        }
        if matches!(self.kind, FieldSpec::RadioGroup { toggle_off: true }) && flags & FieldFlags::NO_TOGGLE_TO_OFF != 0
        {
            return Err(Error::InvalidOp(
                "toggle_off contradicts the NoToggleToOff flag: use one of them",
            ));
        }
        if self.field_kind() != FieldKind::RadioGroup && flags & FieldFlags::NO_TOGGLE_TO_OFF != 0 {
            return Err(Error::InvalidOp("NoToggleToOff is a flag of radio groups"));
        }
        let comb = matches!(self.kind, FieldSpec::Text { comb: true, .. });
        if comb && flags & (FieldFlags::MULTILINE | FieldFlags::PASSWORD | FieldFlags::FILE_SELECT) != 0 {
            return Err(Error::InvalidOp(
                "a comb field can't be multi-line, a password or a file select",
            ));
        }
        Ok(())
    }

    /// Checks everything that needs no document: the geometry, the style, the counts and the
    /// fonts.
    fn check(&self, blobs: &BlobStore) -> Result<()> {
        let invalid = |why: &'static str| Err(Error::InvalidOp(why));
        if self.widgets.is_empty() {
            return invalid("a field needs a widget");
        }
        let signature = self.is_signature();
        if !self.widgets.iter().all(|w| w.is_valid_where(signature)) || !self.appearance.is_valid() {
            return invalid("a widget's rectangle, border or turn, or the text size, is out of range");
        }
        if let FieldSpec::Signature { lock, seed } = &self.kind {
            if self.widgets.len() != 1 {
                return invalid("a signature field has one widget");
            }
            lock.as_ref().map_or(Ok(()), LockSpec::check)?;
            seed.as_ref().map_or(Ok(()), SeedValue::check)?;
        }
        if matches!(self.kind, FieldSpec::CheckBox)
            && self.widgets.len() > 1
            && self.widgets.iter().skip(1).any(|w| w.export.is_some())
        {
            return invalid("a check box's widgets share one export value: give it to the first");
        }
        if let FieldSpec::Text { max_len, comb } = &self.kind
            && *comb
            && max_len.is_none_or(|n| n == 0)
        {
            return invalid("a comb field needs a maximum length");
        }
        self.check_flags()?;
        if let Some(id) = self.fonts.iter().find(|id| blobs.get(id).is_none()) {
            return Err(Error::UnknownBlob(*id));
        }
        if let FieldSpec::PushButton {
            action: Some(action), ..
        } = &self.kind
        {
            action.check()?;
        }
        if let Some(format) = &self.format {
            if !matches!(self.kind, FieldSpec::Text { .. } | FieldSpec::ComboBox { .. }) {
                return invalid("only text fields and combo boxes have a format");
            }
            format.check()?;
        }
        Ok(())
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
    ) -> Result<Effect> {
        self.check(blobs)?;
        let pdfa = build::pdfa_claimed(doc)?;
        let resets = matches!(
            &self.kind,
            FieldSpec::PushButton {
                action: Some(ButtonAction::ResetForm { .. }),
                ..
            }
        );
        if pdfa && (resets || self.format.is_some()) {
            return Err(Error::PdfaFieldActions);
        }
        let form = doc.form()?;
        if let FieldSpec::Signature { seed, .. } = &self.kind {
            check_certification(doc, &form, seed.as_ref())?;
        }
        let place = names::Place::find(doc, &form, &self.name)?;
        if self.field_kind() == FieldKind::Text
            && place.inherits.iter().any(|k| k == "MaxLen")
            && !matches!(self.kind, FieldSpec::Text { max_len: Some(_), .. })
        {
            return Err(Error::InvalidOp(
                "a field above this one sets /MaxLen, which the new field would inherit: give it a max_len of its own",
            ));
        }
        let mut pages = Vec::with_capacity(self.widgets.len());
        let mut touched = Vec::new();
        for w in &self.widgets {
            pages.push(crate::outline::target::page_ref(doc, &w.page)?);
            if !touched.contains(&w.page) {
                touched.push(w.page.clone());
            }
        }
        let plan = build::Plan::new(self, doc, pdfa)?;
        let drawing = draw::Drawing::check(&plan, appearances, blobs)?;
        // Nothing has been written yet: every check is behind us.
        let made = build::write(&plan, doc, &place, &pages, &drawing, appearances, blobs)?;
        if self.tagged.unwrap_or(true) {
            build::tag(doc, &pages, &made.widgets)?;
        }
        let field = FieldId::object(made.field);
        if let Some(format) = &self.format {
            // The one writer of a format, so a field made with one is the field the op would give.
            SetFieldBehaviour::new(field.clone())
                .with_format(Some(format.clone()))
                .apply_to(doc, appearances, blobs)?;
        }
        Ok(Effect {
            pages: touched,
            created_fields: vec![field],
            created_annotations: made.widgets.iter().copied().map(AnnotId::object).collect(),
            ..Effect::default()
        })
    }
}

/// The objects a creation wrote.
pub(super) struct Made {
    /// The terminal field.
    pub(super) field: ObjRef,
    /// Its widgets, in the order of the spec (the field itself, when merged).
    pub(super) widgets: Vec<ObjRef>,
}

/// A text string object.
pub(super) fn text_object(s: &str) -> Object {
    Object::String(laminapdf_cos::PdfString::literal(
        laminapdf_syntax::text::encode_text_string(s),
    ))
}

/// A dictionary of `entries`.
pub(super) fn dict_of<const N: usize>(entries: [(&str, Object); N]) -> Dict {
    entries.into_iter().collect()
}
