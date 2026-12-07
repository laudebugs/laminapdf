//! [`SetFieldBehaviour`]: a field's format, validation and calculation, written as the helper
//! calls Acrobat writes on the field's `/AA` ([E9 plan §2.3], [ADR 0021] §4).
//!
//! Nothing here builds a script from text a caller gives: each call comes from
//! [`FieldBehaviour::helper_calls`], which quotes every string it writes.
//!
//! [E9 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order
//! [ADR 0021]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0021-pdf-javascript-policy.md

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{
    CalculateFunction, DatePattern, FieldBehaviour, FieldId, FieldKind, FieldTrigger, FieldValue, Form, NegativeStyle,
    NumberFormat, PercentFormat, RangeValidate, SeparatorStyle, SimpleCalculate, SpecialFormat, TerminalField,
    partial_names,
};
use serde::{Deserialize, Serialize};

use super::build::pdfa_claimed;
use super::create::{dict_of, text_object};
use super::edit::{aa_from, ancestors, edit_dict, field_object, widget_objects};
use super::order::edit_calculation_order;
use crate::annot::{Appearances, object_dict};
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::forms::appearance::Redraw;
use crate::op::Effect;
use crate::wire;

/// How thousands are grouped and the point written (`sepStyle`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SeparatorSpec {
    /// `1,234.56`.
    #[default]
    CommaDot,
    /// `1234.56`.
    Dot,
    /// `1.234,56`.
    DotComma,
    /// `1234,56`.
    Comma,
    /// `1'234.56`.
    ApostropheDot,
}

/// How a negative number shows (`negStyle`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum NegativeSpec {
    /// A minus sign.
    #[default]
    Minus,
    /// Red, without a sign.
    Red,
    /// In parentheses.
    Parentheses,
    /// Red, in parentheses.
    RedParentheses,
}

/// A special format (`AFSpecial_Format`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SpecialSpec {
    /// `12345`.
    Zip,
    /// `12345-6789`.
    ZipPlus4,
    /// `(555) 123-4567`.
    Phone,
    /// `123-45-6789`.
    Ssn,
}

/// What a calculation computes (`AFSimple_Calculate`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum FunctionSpec {
    /// The sum.
    Sum,
    /// The average.
    Average,
    /// The product.
    Product,
    /// The least.
    Minimum,
    /// The greatest.
    Maximum,
}

impl From<SeparatorSpec> for SeparatorStyle {
    fn from(s: SeparatorSpec) -> Self {
        match s {
            SeparatorSpec::CommaDot => Self::CommaDot,
            SeparatorSpec::Dot => Self::Dot,
            SeparatorSpec::DotComma => Self::DotComma,
            SeparatorSpec::Comma => Self::Comma,
            SeparatorSpec::ApostropheDot => Self::ApostropheDot,
        }
    }
}

impl From<NegativeSpec> for NegativeStyle {
    fn from(s: NegativeSpec) -> Self {
        match s {
            NegativeSpec::Minus => Self::Minus,
            NegativeSpec::Red => Self::Red,
            NegativeSpec::Parentheses => Self::Parentheses,
            NegativeSpec::RedParentheses => Self::RedParentheses,
        }
    }
}

impl From<SpecialSpec> for SpecialFormat {
    fn from(s: SpecialSpec) -> Self {
        match s {
            SpecialSpec::Zip => Self::Zip,
            SpecialSpec::ZipPlus4 => Self::ZipPlus4,
            SpecialSpec::Phone => Self::Phone,
            SpecialSpec::Ssn => Self::Ssn,
        }
    }
}

impl From<FunctionSpec> for CalculateFunction {
    fn from(s: FunctionSpec) -> Self {
        match s {
            FunctionSpec::Sum => Self::Sum,
            FunctionSpec::Average => Self::Average,
            FunctionSpec::Product => Self::Product,
            FunctionSpec::Minimum => Self::Minimum,
            FunctionSpec::Maximum => Self::Maximum,
        }
    }
}

/// How a field shows its value: one of the formats Acrobat's Format tab offers, with the
/// parameters the helper reader takes. The date and time patterns are `util.printd`'s (`mm/dd/yyyy`,
/// `h:MM tt`).
///
/// On the wire: `{ "type": "number", "decimals": 2, "currency": "$", "prepend": true }`,
/// `{ "type": "percent", "decimals": 1 }`, `{ "type": "date", "pattern": "mm/dd/yyyy" }`,
/// `{ "type": "time", "pattern": "HH:MM" }` or `{ "type": "special", "kind": "phone" }`.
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
pub enum FormatSpec {
    /// `AFNumber_Format`: a number with a fixed count of decimals (at most 20).
    Number {
        /// Digits after the point.
        decimals: u8,
        /// Grouping and point; `commaDot` when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        separator: Option<SeparatorSpec>,
        /// How a negative number shows; `minus` when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        negative: Option<NegativeSpec>,
        /// The currency symbol; none when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        currency: Option<String>,
        /// Whether the currency comes first.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        prepend: bool,
    },
    /// `AFPercent_Format`: the number times 100, with a `%`.
    Percent {
        /// Digits after the point.
        decimals: u8,
        /// Grouping and point; `commaDot` when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        separator: Option<SeparatorSpec>,
        /// Whether the `%` comes first.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        prepend: bool,
    },
    /// `AFDate_FormatEx`: a date in a `util.printd` pattern.
    Date {
        /// The pattern, 1 to 128 characters.
        pattern: String,
    },
    /// `AFTime_Format` or `AFTime_FormatEx`: a time in a `util.printd` pattern.
    Time {
        /// The pattern, 1 to 128 characters.
        pattern: String,
    },
    /// `AFSpecial_Format`: a zip code, phone number or social security number.
    Special {
        /// Which.
        kind: SpecialSpec,
    },
}

impl FormatSpec {
    /// Refuses a format that can't be written as a helper call that reads back, before anything
    /// is written.
    pub(super) fn check(&self) -> Result<()> {
        calls(&self.behaviour(), &[]).map(drop)
    }

    /// The behaviour the spec describes, as the helper reader holds it.
    fn behaviour(&self) -> FieldBehaviour {
        match self {
            Self::Number {
                decimals,
                separator,
                negative,
                currency,
                prepend,
            } => FieldBehaviour::NumberFormat(NumberFormat::new(
                *decimals,
                separator.unwrap_or_default().into(),
                negative.unwrap_or_default().into(),
                currency.clone().unwrap_or_default(),
                *prepend,
            )),
            Self::Percent {
                decimals,
                separator,
                prepend,
            } => FieldBehaviour::PercentFormat(PercentFormat::new(
                *decimals,
                separator.unwrap_or_default().into(),
                *prepend,
            )),
            Self::Date { pattern } => FieldBehaviour::DateFormat(DatePattern::new(pattern.clone())),
            Self::Time { pattern } => FieldBehaviour::TimeFormat(DatePattern::new(pattern.clone())),
            Self::Special { kind } => FieldBehaviour::SpecialFormat((*kind).into()),
        }
    }
}

/// The bounds a number must keep, each inclusive and optional (`AFRange_Validate`). A dropdown's
/// "one of the options" rule is no script: it is a combo box without the Edit flag.
///
/// On the wire: `{ "min": 0, "max": 100 }`. The reader's `fieldBehaviour` gives the same bounds as
/// `{ "type": "range", "min": 0, "max": 100 }`: pass them without the `type`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct ValidateSpec {
    /// The least value accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub min: Option<f64>,
    /// The greatest value accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub max: Option<f64>,
}

impl Eq for ValidateSpec {}

impl ValidateSpec {
    /// Bounds `min` and `max`, either optional.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(min: Option<f64>, max: Option<f64>) -> Self {
        Self { min, max }
    }
}

/// A value computed from other fields' (`AFSimple_Calculate`): the function over the terminal
/// fields the names cover (a name of a field with kids covers every field below it).
///
/// On the wire: `{ "function": "sum", "fields": ["price1", "price2"] }`. The reader's
/// `fieldBehaviour` adds `"type": "calculate"`: pass it without the `type`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct CalculateSpec {
    /// What it computes.
    pub function: FunctionSpec,
    /// The fields it reads, by fully qualified name; at least one, and not the field itself.
    pub fields: Vec<String>,
}

impl CalculateSpec {
    /// `function` over `fields`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new<I: IntoIterator<Item = S>, S: Into<String>>(function: FunctionSpec, fields: I) -> Self {
        Self {
            function,
            fields: fields.into_iter().map(Into::into).collect(),
        }
    }
}

/// Sets a text or choice field's format, validation and calculation ([E9 plan §2.3]): each entry
/// that is present is written as Acrobat's helper calls on the field's `/AA`, and `null` removes
/// it. A format writes its `F` (format) and `K` (keystroke) calls, a validation its `V` call and
/// a calculation its `C` call; setting a calculation adds the field to the end of `/CO`, and
/// clearing it takes the field out. Nothing runs: the calls are the fixed set the helper reader
/// recognises, each argument typed and every string quoted.
///
/// - A format or validation fits a text field or combo box, a calculation also a list box;
///   another kind fails `invalid-op`, a signature field `field-is-signature`.
/// - A script that isn't a helper call in a trigger the op sets or clears, on the field or on any
///   of its widgets, is replaced, and each is listed as a `field-script-replaced` warning;
///   clearing a format leaves a keystroke script that isn't a helper call. A trigger a field above
///   holds can't be cleared from below: the op fails `invalid-op`.
/// - On a file that claims PDF/A, setting any helper fails `pdfa-field-actions`; clearing one
///   works.
/// - A calculation reads at least one field the form has, by fully qualified name, and not its own
///   field or one above it; a validation's `min` is at most its `max`.
/// - The widgets are drawn again when a format changes what a held value shows.
///
/// On the wire: `{ "op": "setFieldBehaviour", "args": { "field": "f12.0", "format": { "type":
/// "number", "decimals": 2, "currency": "$", "prepend": true }, "validate": { "min": 0 },
/// "calculate": null } }`.
///
/// [E9 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SetFieldBehaviour {
    /// The field: a terminal field of the form, by its ID.
    #[serde(with = "wire::field_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub field: FieldId,
    /// How the field shows its value (`F` and `K`); `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "FormatSpec | null"))]
    pub format: Option<Option<FormatSpec>>,
    /// What a committed value must satisfy (`V`); `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "ValidateSpec | null"))]
    pub validate: Option<Option<ValidateSpec>>,
    /// How the field's value is computed from other fields' (`C`); `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "CalculateSpec | null"))]
    pub calculate: Option<Option<CalculateSpec>>,
}

/// What an op does to one trigger's script.
enum Change {
    /// Writes this helper call.
    Set(String),
    /// Removes whatever the field holds.
    Remove,
    /// Removes a helper call, and leaves any other script.
    RemoveHelper,
}

impl SetFieldBehaviour {
    /// An op that changes nothing yet of `field`; the `with_` methods add what it changes.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(field: FieldId) -> Self {
        Self {
            field,
            format: None,
            validate: None,
            calculate: None,
        }
    }

    /// The same op setting the format, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_format(mut self, format: Option<FormatSpec>) -> Self {
        self.format = Some(format);
        self
    }

    /// The same op setting the validation, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_validate(mut self, validate: Option<ValidateSpec>) -> Self {
        self.validate = Some(validate);
        self
    }

    /// The same op setting the calculation, or removing it for `None`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_calculate(mut self, calculate: Option<CalculateSpec>) -> Self {
        self.calculate = Some(calculate);
        self
    }

    /// Whether the op sets a helper call, which a PDF/A file can't have.
    const fn sets_a_script(&self) -> bool {
        matches!(self.format, Some(Some(_)))
            || matches!(self.validate, Some(Some(_)))
            || matches!(self.calculate, Some(Some(_)))
    }

    /// Refuses what doesn't fit the field, before anything is written.
    fn check(&self, doc: &laminapdf_model::Document, form: &Form, field: &TerminalField) -> Result<()> {
        let invalid = |why: &'static str| Err(Error::InvalidOp(why));
        let text_like = matches!(field.kind, FieldKind::Text | FieldKind::ComboBox);
        if field.kind == FieldKind::Signature {
            return Err(Error::FieldIsSignature(field.id.clone()));
        }
        if (self.format.is_some() || self.validate.is_some()) && !text_like {
            return invalid("only text fields and combo boxes have a format or validation");
        }
        if self.calculate.is_some() && !(text_like || field.kind == FieldKind::ListBox) {
            return invalid("only text fields, combo boxes and list boxes are calculated");
        }
        if self.sets_a_script() && pdfa_claimed(doc)? {
            return Err(Error::PdfaFieldActions);
        }
        if let Some(Some(v)) = &self.validate
            && (v.min.zip(v.max).is_some_and(|(min, max)| min > max)
                || v.min.is_some_and(|n| !n.is_finite())
                || v.max.is_some_and(|n| !n.is_finite()))
        {
            return invalid("a validation's least value must be a number no greater than its greatest");
        }
        if let Some(Some(c)) = &self.calculate {
            if c.fields.is_empty() {
                return invalid("a calculation reads at least one field");
            }
            if c.fields.iter().any(|n| partial_names(n).is_err()) {
                return invalid("a calculation names its fields by fully qualified name");
            }
            let covers =
                |name: &str, below: &str| below == name || below.strip_prefix(name).is_some_and(|r| r.starts_with('.'));
            if c.fields.iter().any(|n| covers(n, &field.name)) {
                return invalid("a calculation can't read its own field, or a field above it");
            }
            if c.fields.iter().any(|n| !form.fields.iter().any(|f| covers(n, &f.name))) {
                return invalid("a calculation can only read fields the form has");
            }
        }
        Ok(())
    }

    /// The change to each trigger's script.
    fn changes(&self) -> Result<Vec<(FieldTrigger, Change)>> {
        let mut out = Vec::new();
        match &self.format {
            Some(Some(spec)) => out.extend(calls(
                &spec.behaviour(),
                &[FieldTrigger::Format, FieldTrigger::Keystroke],
            )?),
            Some(None) => {
                out.push((FieldTrigger::Format, Change::Remove));
                out.push((FieldTrigger::Keystroke, Change::RemoveHelper));
            }
            None => {}
        }
        match &self.validate {
            Some(Some(v)) => out.extend(calls(
                &FieldBehaviour::RangeValidate(RangeValidate::new(v.min, v.max)),
                &[FieldTrigger::Validate],
            )?),
            Some(None) => out.push((FieldTrigger::Validate, Change::Remove)),
            None => {}
        }
        match &self.calculate {
            Some(Some(c)) => out.extend(calls(
                &FieldBehaviour::SimpleCalculate(SimpleCalculate::new(c.function.into(), c.fields.iter().cloned())),
                &[FieldTrigger::Calculate],
            )?),
            Some(None) => out.push((FieldTrigger::Calculate, Change::Remove)),
            None => {}
        }
        Ok(out)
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
        self.check(doc, &form, field)?;
        let changes = self.changes()?;
        let at = field_object(field)?;
        let widgets = widget_objects(field);
        // What each object (the field, and every kid widget the reader would start from) holds in
        // its own `/AA`, and whether each script is a helper call.
        let mut own: Vec<(ObjRef, Vec<(FieldTrigger, bool)>)> = Vec::new();
        for r in std::iter::once(at).chain(widgets.iter().copied().filter(|w| *w != at)) {
            own.push((r, doc.own_triggers(r)?));
        }
        let holds = |trigger: FieldTrigger| own.iter().any(|(_, t)| t.iter().any(|(k, _)| *k == trigger));
        let mut replaced: Vec<(String, String)> = Vec::new();
        for (trigger, change) in &changes {
            // Clearing a trigger the field doesn't hold leaves what it inherits in force.
            let clears = matches!(change, Change::Remove | Change::RemoveHelper);
            if clears && !holds(*trigger) && ancestors_hold(doc, at, *trigger)? {
                return Err(Error::InvalidOp(
                    "a field above this one holds the script, which the field would inherit: change it there",
                ));
            }
            // A script that isn't a helper call goes only when the op sets or clears its trigger,
            // and each such script is reported, on the field or on any of its widgets.
            let goes = !matches!(change, Change::RemoveHelper);
            let item = (field.name.clone(), trigger.key().to_owned());
            let loses_a_script = own
                .iter()
                .any(|(_, t)| t.iter().any(|(k, helper)| k == trigger && !helper));
            if goes && loses_a_script && !replaced.contains(&item) {
                replaced.push(item);
            }
        }
        for (r, held) in &own {
            let edit = |aa: &mut Dict| {
                for (trigger, change) in &changes {
                    let helper = held.iter().any(|(k, helper)| k == trigger && *helper);
                    match change {
                        // A kid widget's own script in a trigger the op writes would shadow the
                        // field's, since the reader starts at the widget: it is taken off.
                        Change::Set(text) if *r == at => {
                            aa.insert(trigger.key(), Object::Dict(javascript(text)));
                        }
                        Change::Set(_) | Change::Remove => {
                            aa.remove(trigger.key());
                        }
                        Change::RemoveHelper => {
                            if helper {
                                aa.remove(trigger.key());
                            }
                        }
                    }
                }
            };
            write_aa(doc, *r, *r == at, &edit)?;
        }
        match &self.calculate {
            Some(Some(_)) => edit_calculation_order(doc, |items| {
                if !items.iter().any(|i| i.as_ref() == Some(at)) {
                    items.push(Object::Ref(at));
                }
            })?,
            Some(None) => edit_calculation_order(doc, |items| items.retain(|i| i.as_ref() != Some(at)))?,
            None => {}
        }
        if self.format.is_some() {
            redraw(doc, &self.field, appearances, blobs)?;
        }
        Ok(Effect {
            pages: field.pages(),
            scripts_replaced: replaced,
            ..Effect::default()
        })
    }
}

/// The helper calls that write `behaviour`, for the triggers in `only`.
fn calls(behaviour: &FieldBehaviour, only: &[FieldTrigger]) -> Result<Vec<(FieldTrigger, Change)>> {
    let written = behaviour.helper_calls().ok_or(Error::InvalidOp(
        "the behaviour can't be written as a helper call that reads back: at most 20 decimals, a pattern of 1 to 128 characters, finite bounds",
    ))?;
    Ok(written
        .into_iter()
        .filter(|(t, _)| only.contains(t))
        .map(|(t, text)| (t, Change::Set(text)))
        .collect())
}

/// Draws the widgets of a field that holds a value again, now that its format may show it
/// another way.
fn redraw(
    doc: &mut laminapdf_model::Document,
    field: &FieldId,
    appearances: Option<&dyn Appearances>,
    blobs: &BlobStore,
) -> Result<()> {
    let form = doc.form()?;
    let Some(field) = form.field(field) else {
        return Ok(());
    };
    let has_value = match &field.value {
        Some(FieldValue::Text(t)) => !t.is_empty(),
        Some(FieldValue::Choice(c)) => !c.is_empty(),
        _ => false,
    };
    if !has_value {
        return Ok(());
    }
    let behaviour = doc.field_behaviour(field)?;
    if let Some(redraw) = Redraw::fresh(doc, field, &behaviour, None, appearances, blobs)? {
        redraw.write(doc, &[], appearances, blobs)?;
    }
    Ok(())
}

/// A JavaScript action holding `script` (§12.6.4.17).
fn javascript(script: &str) -> Dict {
    dict_of([("S", Object::name("JavaScript")), ("JS", text_object(script))])
}

/// The `/AA` dictionary `dict` holds, whether direct or an object of its own.
fn aa_of(doc: &laminapdf_model::Document, dict: &Dict) -> Result<Dict> {
    aa_from(doc, dict.get("AA"))
}

/// Changes the `/AA` of object `r` with `edit`. The dictionary is written back direct, so an
/// `/AA` object that other objects share is never changed: it is left as it was. `create` is
/// whether `/AA` is made when the object has none; without it an object with none is left alone.
fn write_aa(doc: &mut laminapdf_model::Document, r: ObjRef, create: bool, edit: &dyn Fn(&mut Dict)) -> Result<()> {
    let Some(dict) = object_dict(doc, r)? else {
        return Ok(());
    };
    if dict.get("AA").is_none() && !create {
        return Ok(());
    }
    let before = aa_of(doc, &dict)?;
    let mut aa = before.clone();
    edit(&mut aa);
    if aa == before && dict.get("AA").is_some() {
        return Ok(());
    }
    edit_dict(doc, r, |d| {
        if aa.is_empty() {
            d.remove("AA");
        } else {
            d.insert("AA", Object::Dict(aa));
        }
    })
}

/// Whether a field above `at` holds a helper call for `trigger` in its `/AA`.
fn ancestors_hold(doc: &laminapdf_model::Document, at: ObjRef, trigger: FieldTrigger) -> Result<bool> {
    // Only a helper call stays in force once the field is cleared: a script that isn't one is
    // never run, so a field above holding one is no reason to refuse.
    for (r, _) in ancestors(doc, at)? {
        if doc.own_triggers(r)?.iter().any(|(k, helper)| *k == trigger && *helper) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl SeparatorSpec {
    /// Every value, in `sepStyle`'s order.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [
        Self::CommaDot,
        Self::Dot,
        Self::DotComma,
        Self::Comma,
        Self::ApostropheDot,
    ];
}

impl NegativeSpec {
    /// Every value, in `negStyle`'s order.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 4] = [Self::Minus, Self::Red, Self::Parentheses, Self::RedParentheses];
}

impl SpecialSpec {
    /// Every value, in `AFSpecial_Format`'s order.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 4] = [Self::Zip, Self::ZipPlus4, Self::Phone, Self::Ssn];
}

impl FunctionSpec {
    /// Every value, in the order the reader lists them.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [Self::Sum, Self::Average, Self::Product, Self::Minimum, Self::Maximum];
}

#[cfg(test)]
mod tests {
    use super::*;

    // The matches below have no wildcard: a new variant is a compile error here, which is the
    // reminder to add it to `ALL` and to the wire names pinned beneath.
    const fn separator_at(s: SeparatorSpec) -> usize {
        match s {
            SeparatorSpec::CommaDot => 0,
            SeparatorSpec::Dot => 1,
            SeparatorSpec::DotComma => 2,
            SeparatorSpec::Comma => 3,
            SeparatorSpec::ApostropheDot => 4,
        }
    }

    const fn negative_at(s: NegativeSpec) -> usize {
        match s {
            NegativeSpec::Minus => 0,
            NegativeSpec::Red => 1,
            NegativeSpec::Parentheses => 2,
            NegativeSpec::RedParentheses => 3,
        }
    }

    const fn special_at(s: SpecialSpec) -> usize {
        match s {
            SpecialSpec::Zip => 0,
            SpecialSpec::ZipPlus4 => 1,
            SpecialSpec::Phone => 2,
            SpecialSpec::Ssn => 3,
        }
    }

    const fn function_at(s: FunctionSpec) -> usize {
        match s {
            FunctionSpec::Sum => 0,
            FunctionSpec::Average => 1,
            FunctionSpec::Product => 2,
            FunctionSpec::Minimum => 3,
            FunctionSpec::Maximum => 4,
        }
    }

    fn names<T: Serialize>(all: &[T]) -> Vec<String> {
        all.iter()
            .map(|v| serde_json::to_value(v).unwrap().as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn all_lists_every_value_once_in_order() {
        assert!(
            SeparatorSpec::ALL
                .iter()
                .enumerate()
                .all(|(i, s)| separator_at(*s) == i)
        );
        assert!(NegativeSpec::ALL.iter().enumerate().all(|(i, s)| negative_at(*s) == i));
        assert!(SpecialSpec::ALL.iter().enumerate().all(|(i, s)| special_at(*s) == i));
        assert!(FunctionSpec::ALL.iter().enumerate().all(|(i, s)| function_at(*s) == i));
    }

    /// The names are the ones the reader's `fieldBehaviour` gives (`laminapdf-wasm`'s
    /// `form_behaviour.rs`, pinned there too), so a field reads back in the words it was set in.
    #[test]
    fn the_wire_names_are_pinned() {
        assert_eq!(
            [
                names(&SeparatorSpec::ALL),
                names(&NegativeSpec::ALL),
                names(&SpecialSpec::ALL),
                names(&FunctionSpec::ALL),
            ],
            [
                ["commaDot", "dot", "dotComma", "comma", "apostropheDot"]
                    .map(String::from)
                    .to_vec(),
                ["minus", "red", "parentheses", "redParentheses"]
                    .map(String::from)
                    .to_vec(),
                ["zip", "zipPlus4", "phone", "ssn"].map(String::from).to_vec(),
                ["sum", "average", "product", "minimum", "maximum"]
                    .map(String::from)
                    .to_vec(),
            ]
        );
    }

    /// Each value becomes the model value whose helper argument is its place in `ALL`.
    #[test]
    fn each_value_is_written_as_the_argument_at_its_place() {
        let number = |s: SeparatorSpec, n: NegativeSpec| -> String {
            let b = FormatSpec::Number {
                decimals: 0,
                separator: Some(s),
                negative: Some(n),
                currency: None,
                prepend: false,
            }
            .behaviour();
            b.helper_calls().unwrap().remove(0).1
        };
        for (i, s) in SeparatorSpec::ALL.into_iter().enumerate() {
            assert_eq!(
                number(s, NegativeSpec::Minus),
                format!("AFNumber_Format(0, {i}, 0, 0, \"\", false);")
            );
        }
        for (i, n) in NegativeSpec::ALL.into_iter().enumerate() {
            assert_eq!(
                number(SeparatorSpec::CommaDot, n),
                format!("AFNumber_Format(0, 0, {i}, 0, \"\", false);")
            );
        }
        for (i, k) in SpecialSpec::ALL.into_iter().enumerate() {
            let call = FormatSpec::Special { kind: k }
                .behaviour()
                .helper_calls()
                .unwrap()
                .remove(0)
                .1;
            assert_eq!(call, format!("AFSpecial_Format({i});"));
        }
        for (i, f) in FunctionSpec::ALL.into_iter().enumerate() {
            let calc = FieldBehaviour::SimpleCalculate(SimpleCalculate::new(f.into(), ["a"]));
            let written = calc.helper_calls().unwrap().remove(0).1;
            let name = ["SUM", "AVG", "PRD", "MIN", "MAX"][i];
            assert_eq!(written, format!("AFSimple_Calculate(\"{name}\", new Array (\"a\"));"));
        }
    }
}
