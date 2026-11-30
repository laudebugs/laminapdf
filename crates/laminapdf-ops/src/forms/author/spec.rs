//! What a new field is made of: its kind, its widgets, its text style and, for a push button,
//! its action ([E9 plan §2.1]).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_model::{PageId, UserSpaceRect};
use serde::{Deserialize, Serialize};

use super::signature::{LockSpec, SeedValue};
use crate::annot::{AnnotColor, Border, BorderStyle, StandardFamily, TextAlign};
use crate::wire;

/// What kind of field [`CreateField`](crate::CreateField) makes, and the entries only that kind
/// has (ISO 32000-2 §12.7.5). Flags that several kinds share (read-only, required, multi-line,
/// password) are [`CreateField::flags`](crate::CreateField::flags).
///
/// On the wire: `{ "type": "text", "maxLen": 10 }`, `{ "type": "checkBox" }`, `{ "type":
/// "radioGroup" }`, `{ "type": "comboBox", "options": [{ "export": "uk", "display": "United
/// Kingdom" }] }`, `{ "type": "listBox", "options": [...], "multiSelect": true }` or `{ "type":
/// "pushButton", "caption": "Reset" }` or `{ "type": "signature", "lock": { "action": "all" } }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum FieldSpec {
    /// A text field (`/Tx`): one line, or several with the `Multiline` flag.
    Text {
        /// `/MaxLen`: the most characters the field takes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        max_len: Option<u32>,
        /// `Comb`: the box is split into `max_len` cells of equal width; needs `max_len`.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        comb: bool,
    },
    /// A check box: one widget, with an on-state named for its export value.
    CheckBox,
    /// A radio group: a parent field with one widget per option; each widget's export value
    /// names its on-state.
    RadioGroup {
        /// Whether turning the chosen button off leaves none on; false when absent, as Acrobat
        /// makes a group (`NoToggleToOff`).
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        toggle_off: bool,
    },
    /// A drop-down list (`/Ch` with `Combo`).
    ComboBox {
        /// `/Opt`.
        options: Vec<FieldOption>,
        /// `Edit`: text may be typed besides the options.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        editable: bool,
    },
    /// A list box (`/Ch`).
    ListBox {
        /// `/Opt`.
        options: Vec<FieldOption>,
        /// `MultiSelect`: several options may be chosen.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        multi_select: bool,
    },
    /// A push button (`/Btn` with `Pushbutton`): it holds no value.
    PushButton {
        /// `/MK /CA`: the text on the button.
        caption: String,
        /// What pressing it does.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        action: Option<ButtonAction>,
    },
    /// An unsigned signature field (`/Sig`) that a signing flow signs later ([E9 plan §2.2]). Its
    /// widget may have a rectangle of no size, which makes it an invisible signature. Creating
    /// it sets the form's `/SigFlags` bit 1; an invisible one at the root of the form is class
    /// `Signature`, any other `Document`.
    ///
    /// [E9 plan §2.2]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#22-signature-fields
    Signature {
        /// `/Lock`: the fields signing this one locks.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        lock: Option<LockSpec>,
        /// `/SV`: what the signer is asked or required to use.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        seed: Option<SeedValue>,
    },
}

impl FieldSpec {
    /// A signature field with no lock and no seed values.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn signature() -> Self {
        Self::Signature { lock: None, seed: None }
    }

    /// A radio group whose chosen button stays on.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn radio_group() -> Self {
        Self::RadioGroup { toggle_off: false }
    }

    /// A single-line text field with no maximum length.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn text() -> Self {
        Self::Text {
            max_len: None,
            comb: false,
        }
    }
}

/// One entry of a choice field's `/Opt`: the value exported and, when it differs, the text shown.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct FieldOption {
    /// The export value.
    pub export: String,
    /// The text shown; the export value when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub display: Option<String>,
}

impl FieldOption {
    /// An option shown as it is exported.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(export: impl Into<String>) -> Self {
        Self {
            export: export.into(),
            display: None,
        }
    }

    /// The same option shown as `display`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn shown_as(mut self, display: impl Into<String>) -> Self {
        self.display = Some(display.into());
        self
    }
}

/// What pressing a push button does: one of the two form actions a form author needs
/// (ISO 32000-2 §12.7.6). Nothing runs in the library: the reader's action runner does, after
/// the user confirms a submit.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum ButtonAction {
    /// Reset fields to their default values (§12.7.6.3). A file that claims PDF/A refuses it
    /// (`pdfa-field-actions`, ISO 19005-2 §6.6.1).
    ResetForm {
        /// Fully qualified names; every field when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        fields: Vec<String>,
        /// Whether `fields` are the ones reset (else the ones left out).
        #[serde(default = "yes")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        include: bool,
    },
    /// Send the form to an address (§12.7.6.2).
    SubmitForm {
        /// An absolute `http` or `https` address.
        url: String,
        /// How the values are sent.
        #[serde(default)]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        format: SubmitEncoding,
        /// Fully qualified names; every field when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        fields: Vec<String>,
        /// Whether `fields` are the ones sent (else the ones left out).
        #[serde(default = "yes")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        include: bool,
    },
}

impl ButtonAction {
    /// Refuses a submit address that isn't an absolute `http` or `https` URL.
    ///
    /// # Errors
    /// `invalid-op`.
    pub(super) fn check(&self) -> crate::error::Result<()> {
        let Self::SubmitForm { url, .. } = self else {
            return Ok(());
        };
        crate::outline::target::checked_uri(url)
            .ok()
            .filter(|u| {
                u.split_once(':')
                    .is_some_and(|(scheme, _)| ["http", "https"].iter().any(|s| scheme.eq_ignore_ascii_case(s)))
            })
            .map(|_| ())
            .ok_or(crate::error::Error::InvalidOp(
                "a submit button's address must be an absolute http or https URL",
            ))
    }
}

/// How a `SubmitForm` button sends the values.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub enum SubmitEncoding {
    /// Forms Data Format (the default).
    #[default]
    Fdf,
    /// XML Forms Data Format.
    Xfdf,
    /// HTML form encoding (`name=value&…`).
    Html,
    /// The whole PDF file.
    Pdf,
}

/// A new field's text style: `/DA`'s font, size and colour, and `/Q` ([E9 plan §2.1]).
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct FieldTextStyle {
    /// A standard 14 family (Helvetica when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub family: Option<StandardFamily>,
    /// The size in points; 0 fits the text to the box.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub size: f64,
    /// The text colour (black when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub color: Option<AnnotColor>,
    /// `/Q`.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub align: TextAlign,
}

impl Eq for FieldTextStyle {}

/// One widget of a new field: where it is and how it looks ([E9 plan §2.1]).
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct WidgetSpec {
    /// The page it is on.
    #[serde(with = "wire::page_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub page: PageId,
    /// Its `/Rect` in the page's default user space.
    #[serde(with = "wire::user_space_rect")]
    #[cfg_attr(
        feature = "tsify",
        tsify(type = "{ x0: number; y0: number; x1: number; y1: number }")
    )]
    pub rect: UserSpaceRect,
    /// For a check box or a radio button, the value it exports: its on-state is named for it
    /// when it is a plain name, else for the widget's place. A check box exports `Yes` and a
    /// radio button its place when this is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub export: Option<String>,
    /// The border's width and style (`/BS`); solid or dashed, never cloudy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub border: Option<Border>,
    /// The border's colour (`/MK /BC`); the border draws only with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub border_color: Option<AnnotColor>,
    /// The background (`/MK /BG`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub background: Option<AnnotColor>,
    /// How far the content is turned, counterclockwise (`/MK /R`): 0, 90, 180 or 270.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub rotation: u16,
    /// Whether the widget prints (the `Print` flag); true when absent.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub print: bool,
}

impl Eq for WidgetSpec {}

impl WidgetSpec {
    /// A widget on `page` at `rect`, with no export value, border or background, printing.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(page: PageId, rect: UserSpaceRect) -> Self {
        Self {
            page,
            rect,
            export: None,
            border: None,
            border_color: None,
            background: None,
            rotation: 0,
            print: true,
        }
    }

    /// The same widget exporting `export`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn exporting(mut self, export: impl Into<String>) -> Self {
        self.export = Some(export.into());
        self
    }

    /// Whether the geometry and look are well formed: a rectangle of finite, positive size, a
    /// turn in quarters, a finite non-negative solid or dashed border.
    pub(crate) fn is_valid(&self) -> bool {
        self.is_valid_where(false)
    }

    /// [`WidgetSpec::is_valid`], except that a rectangle of no size is well formed when `hidden`
    /// allows it: an invisible signature field's.
    pub(super) fn is_valid_where(&self, hidden: bool) -> bool {
        (rect_is_valid(&self.rect) || (hidden && self.is_zero_size()))
            && self.rotation.is_multiple_of(90)
            && self.rotation < 360
            && self
                .border
                .as_ref()
                .is_none_or(|b| b.width.is_finite() && b.width >= 0.0 && !matches!(b.style, BorderStyle::Cloudy { .. }))
    }
}

impl WidgetSpec {
    /// Whether the rectangle has no size at all: how an invisible signature is written.
    pub(super) const fn is_zero_size(&self) -> bool {
        let r = &self.rect;
        // Two comparisons each, since `==` on floats is a lint here: equal when neither is less.
        r.x0.is_finite()
            && r.y0.is_finite()
            && r.x1.is_finite()
            && r.y1.is_finite()
            && r.x1 <= r.x0
            && r.x1 >= r.x0
            && r.y1 <= r.y0
            && r.y1 >= r.y0
    }
}

/// Whether `r` has finite corners and a positive size.
pub(super) fn rect_is_valid(r: &UserSpaceRect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()) && r.x1 > r.x0 && r.y1 > r.y0
}

impl FieldTextStyle {
    /// `/Q` for the alignment: 0 left, 1 centred, 2 right.
    pub(super) const fn quadding(&self) -> i64 {
        match self.align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        }
    }

    /// Whether the size is a finite, non-negative number of points.
    pub(crate) fn is_valid(&self) -> bool {
        self.size.is_finite() && self.size >= 0.0
    }
}

const fn yes() -> bool {
    true
}

/// Whether `v` is zero, for `skip_serializing_if`.
pub(super) fn is_zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
