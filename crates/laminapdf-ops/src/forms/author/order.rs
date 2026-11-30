//! [`SetCalculationOrder`] and [`SetTabOrder`]: the order the form's calculations run in
//! (`/AcroForm /CO`) and the order Tab visits a page's widgets in (`/Tabs` and `/Annots`)
//! ([E9 plan §2.3]).
//!
//! [E9 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order

use std::collections::BTreeSet;

use laminapdf_cos::{ObjRef, Object};
use laminapdf_model::{AnnotId, FieldId, PageId};
use serde::{Deserialize, Serialize};

use super::edit::{array_items, edit_dict, field_object};
use super::form_tree::{read_form, write_form};
use crate::annot::object_dict;
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::wire;

/// Changes the items of `/AcroForm /CO`, which are written back as an array of their own in the
/// form dictionary (an array object the form had stays as it was, in case another object refers
/// to it); an empty list removes `/CO`. A file without a form is left alone.
pub(super) fn edit_calculation_order(
    doc: &mut laminapdf_model::Document,
    f: impl FnOnce(&mut Vec<Object>),
) -> Result<()> {
    let (held, form) = read_form(doc)?;
    let Some(mut acro) = form else { return Ok(()) };
    let mut items = array_items(doc, acro.get("CO"))?;
    let before = items.clone();
    f(&mut items);
    if items == before && (acro.get("CO").is_some() || items.is_empty()) {
        return Ok(());
    }
    if items.is_empty() {
        acro.remove("CO");
    } else {
        acro.insert("CO", Object::Array(items));
    }
    write_form(doc, held.as_ref(), acro)
}

/// Sets the order the form's calculations run in ([E9 plan §2.3]): `/AcroForm /CO`, which lists
/// every calculated field once. `fields` must be exactly the fields that have a calculation
/// (a `C` action of any kind, as [`Document::calculates`](laminapdf_model::Document::calculates)
/// reads it), each once, or the op fails `invalid-op` and changes nothing. A form with no
/// calculated field takes an empty list, which removes `/CO`.
///
/// On the wire: `{ "op": "setCalculationOrder", "args": { "fields": ["f12.0", "f13.0"] } }`.
///
/// [E9 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SetCalculationOrder {
    /// The calculated fields, by ID, in the order they calculate.
    #[serde(with = "wire::field_ids")]
    #[cfg_attr(feature = "tsify", tsify(type = "string[]"))]
    pub fields: Vec<FieldId>,
}

impl SetCalculationOrder {
    /// The op that calculates `fields` in this order.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(fields: Vec<FieldId>) -> Self {
        Self { fields }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let form = doc.form()?;
        let mut listed = BTreeSet::new();
        let mut order = Vec::with_capacity(self.fields.len());
        for id in &self.fields {
            let field = form.field(id).ok_or_else(|| Error::UnknownField(id.clone()))?;
            let at = field_object(field)?;
            if !listed.insert(at) {
                return Err(Error::InvalidOp("a field is listed in the calculation order twice"));
            }
            order.push(Object::Ref(at));
        }
        let mut calculated = BTreeSet::new();
        for field in &form.fields {
            if doc.calculates(field)?
                && let Ok(at) = field_object(field)
            {
                calculated.insert(at);
            }
        }
        if listed != calculated {
            return Err(Error::InvalidOp(
                "the calculation order must list exactly the fields that have a calculation, each once",
            ));
        }
        edit_calculation_order(doc, |items| *items = order)?;
        Ok(Effect::default())
    }
}

/// How Tab moves through a page's widgets.
///
/// On the wire: `{ "type": "rows" }`, `{ "type": "columns" }`, `{ "type": "structure" }` or
/// `{ "type": "custom", "widgets": ["a7.0", "a9.0"] }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum TabOrderSpec {
    /// `/Tabs /R`: row by row from the top, each row left to right.
    Rows,
    /// `/Tabs /C`: column by column from the left, each column top to bottom.
    Columns,
    /// `/Tabs /S`: the structure tree's order; needs a tagged file.
    Structure,
    /// The page's widgets in the order listed, as the page's `/Annots` holds them, with `/Tabs
    /// /A` (PDF 2.0). Every other annotation keeps its place.
    Custom {
        /// Every widget on the page, once, by ID.
        #[serde(with = "wire::annot_ids")]
        #[cfg_attr(feature = "tsify", tsify(type = "string[]"))]
        widgets: Vec<AnnotId>,
    },
}

/// Sets the order Tab visits a page's widgets in ([E9 plan §2.3]). `Rows`, `Columns` and
/// `Structure` set the page's `/Tabs` (`/R`, `/C`, `/S`); `Structure` on a file that isn't
/// tagged fails `tab-order-needs-structure`. `Custom` lists the widgets and reorders them within
/// the page's `/Annots`, keeping every other annotation where it was, and sets `/Tabs /A` in a
/// PDF 2.0 file. `/A` is new in 2.0, so a file below it loses the page's `/Tabs` instead, and the
/// widgets keep the order of `/Annots`, which is where Lamina PDF's reader and, by the standard's
/// default, other readers put them. A list that misses a widget of the page, repeats one or names
/// another fails `tab-order-invalid`.
/// A file that claims PDF/UA-1 needs `/S` on every page with annotations (ISO 14289-1 §7.18.3),
/// so there only `Structure` is accepted, the others failing `tab-order-needs-structure`.
///
/// On the wire: `{ "op": "setTabOrder", "args": { "page": "p3.0", "order": { "type": "rows" } } }`.
///
/// [E9 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SetTabOrder {
    /// The page, by its ID.
    #[serde(with = "wire::page_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub page: PageId,
    /// The order.
    pub order: TabOrderSpec,
}

impl SetTabOrder {
    /// The op that gives `page` the tab order `order`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(page: PageId, order: TabOrderSpec) -> Self {
        Self { page, order }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let pages = doc.pages()?;
        let page = pages
            .by_id(&self.page)
            .ok_or_else(|| Error::UnknownPage(self.page.clone()))?;
        let at = page.obj_ref().ok_or_else(|| Error::DirectPage(self.page.clone()))?;
        let claims_pdfua = crate::metadata::read_metadata(doc)?.pdfua.is_some();
        let (tabs, annots) = match &self.order {
            TabOrderSpec::Rows => (Some("R"), None),
            TabOrderSpec::Columns => (Some("C"), None),
            TabOrderSpec::Structure => {
                if doc.structure()?.is_none() {
                    return Err(Error::TabOrderNeedsStructure);
                }
                (Some("S"), None)
            }
            // `/A` is PDF 2.0's: a file below 2.0 takes no `/Tabs`, which every reader takes to
            // mean the order of `/Annots` (ISO 32000-1, Table 30).
            TabOrderSpec::Custom { widgets } => {
                let pdf2 = doc.is_pdf2()?;
                (pdf2.then_some("A"), Some(self.reordered(doc, at, widgets)?))
            }
        };
        if claims_pdfua && tabs != Some("S") {
            return Err(Error::TabOrderNeedsStructure);
        }
        edit_dict(doc, at, |d| {
            match tabs {
                Some(tabs) => {
                    d.insert("Tabs", Object::name(tabs));
                }
                None => {
                    d.remove("Tabs");
                }
            }
            if let Some(items) = annots {
                d.insert("Annots", Object::Array(items));
            }
        })?;
        Ok(Effect {
            pages: vec![self.page.clone()],
            ..Effect::default()
        })
    }

    /// The page's `/Annots` with its widgets in the order of `widgets`, every other annotation in
    /// the place it held.
    fn reordered(&self, doc: &laminapdf_model::Document, page: ObjRef, widgets: &[AnnotId]) -> Result<Vec<Object>> {
        let on_page: BTreeSet<ObjRef> = doc.page_widgets(&self.page)?.into_iter().map(|w| w.widget).collect();
        let mut order = Vec::with_capacity(widgets.len());
        let mut seen = BTreeSet::new();
        for id in widgets {
            let r = id.as_lamina_id().obj_ref().ok_or(Error::TabOrderInvalid)?;
            if !on_page.contains(&r) || !seen.insert(r) {
                return Err(Error::TabOrderInvalid);
            }
            order.push(r);
        }
        if seen != on_page {
            return Err(Error::TabOrderInvalid);
        }
        let dict = object_dict(doc, page)?.unwrap_or_default();
        let items = array_items(doc, dict.get("Annots"))?;
        let mut next = order.into_iter();
        // A widget the array lists twice holds two places: a page widget is read once, so the
        // places beyond the widgets listed keep what they hold.
        Ok(items
            .into_iter()
            .map(|item| match item.as_ref() {
                Some(r) if on_page.contains(&r) => next.next().map_or(item, Object::Ref),
                _ => item,
            })
            .collect())
    }
}
