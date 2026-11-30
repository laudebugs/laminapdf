//! [`MoveWidget`], [`AddWidget`] and [`RemoveWidget`]: where a field's widgets are, a radio
//! option, or the same field shown again on another page ([E9 plan §2.1]).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{AnnotId, FieldId, FieldKind, FieldValue, Form, PageId, TerminalField, UserSpaceRect};
use serde::{Deserialize, Serialize};

use super::build::{plain, tag, widget_entries};
use super::create::text_object;
use super::edit::{edit_dict, field_object, mk_caption};
use super::form_tree::{edit_list, link, parent_of};
use super::mentions::{Rewrite, clean};
use super::spec::{WidgetSpec, rect_is_valid};
use crate::annot::add::rect_object;
use crate::annot::{Appearances, every_annotation, object_dict, remove_annotations};
use crate::blob::BlobStore;
use crate::class::ModificationClass;
use crate::error::{Error, Result};
use crate::forms::appearance::{Only, Redraw};
use crate::link::append_annot;
use crate::op::Effect;
use crate::widgets::AuthoredField;
use crate::wire;

/// The field that has `widget`.
fn field_of<'a>(form: &'a Form, widget: &AnnotId) -> Result<&'a TerminalField> {
    form.fields
        .iter()
        .find(|f| f.widgets.iter().any(|w| w.id == *widget))
        .ok_or_else(|| Error::UnknownAnnotation(widget.clone()))
}

/// Draws `field`'s `only` widget (or every one) afresh from the document as it is now.
fn redraw(
    doc: &mut laminapdf_model::Document,
    field: &FieldId,
    only: Option<&Only>,
    appearances: Option<&dyn Appearances>,
    blobs: &BlobStore,
) -> Result<()> {
    let form = doc.form()?;
    let Some(field) = form.field(field) else {
        return Ok(());
    };
    let behaviour = doc.field_behaviour(field)?;
    if let Some(redraw) = Redraw::fresh(doc, field, &behaviour, only, appearances, blobs)? {
        redraw.write(doc, &[], appearances, blobs)?;
    }
    Ok(())
}

/// Moves or resizes a field's widget on its page ([E9 plan §2.1]): `/Rect` changes and the
/// widget's appearances are drawn again for the new size. The widget stays on its page; moving
/// it to another is [`RemoveWidget`] and [`AddWidget`] in one transaction, so the save planner
/// sees both pages. A signed signature field's widget is held by the save planner
/// (`Restriction::SignedWidget`).
///
/// On the wire: `{ "op": "moveWidget", "args": { "widget": "a12.0", "rect": { "x0": 72, "y0": 600,
/// "x1": 300, "y1": 620 } } }`.
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct MoveWidget {
    /// The widget, by its ID.
    #[serde(with = "wire::annot_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub widget: AnnotId,
    /// Its new `/Rect` in the page's default user space.
    #[serde(with = "wire::user_space_rect")]
    #[cfg_attr(
        feature = "tsify",
        tsify(type = "{ x0: number; y0: number; x1: number; y1: number }")
    )]
    pub rect: UserSpaceRect,
}

impl Eq for MoveWidget {}

impl MoveWidget {
    /// The op that puts `widget` at `rect`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(widget: AnnotId, rect: UserSpaceRect) -> Self {
        Self { widget, rect }
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
    ) -> Result<Effect> {
        if !rect_is_valid(&self.rect) {
            return Err(Error::InvalidOp("a widget's rectangle is out of range"));
        }
        let form = doc.form()?;
        let field = field_of(&form, &self.widget)?;
        let at = self
            .widget
            .as_lamina_id()
            .obj_ref()
            .ok_or_else(|| Error::UnknownAnnotation(self.widget.clone()))?;
        let authored = AuthoredField::new(Some(field.id.clone()), Vec::new(), ModificationClass::Document);
        let pages: Vec<PageId> = field
            .widgets
            .iter()
            .filter(|w| w.id == self.widget)
            .filter_map(|w| w.page.clone())
            .collect();
        let id = field.id.clone();
        edit_dict(doc, at, |d| {
            d.insert("Rect", rect_object(&self.rect));
        })?;
        let only = Only {
            widget: at,
            on_state: None,
        };
        redraw(doc, &id, Some(&only), appearances, blobs)?;
        Ok(Effect {
            pages,
            authored: vec![authored],
            ..Effect::default()
        })
    }
}

/// Takes a widget off its field ([E9 plan §2.1]): out of its page's `/Annots`, its field's
/// `/Kids`, the structure tree and the file's objects. A radio group keeps its other buttons: when
/// the group's `/Opt` holds the export values, the entry goes and the buttons after this one move
/// up with theirs, since a button's state is named for its place there. A group left with no
/// button, or a field whose widget is the field itself, is deleted with
/// [`DeleteField`](crate::DeleteField) instead (`invalid-op`). The file's earlier revisions keep
/// the widget ([`Applied::still_in_earlier_revisions`](crate::Applied::still_in_earlier_revisions)).
///
/// On the wire: `{ "op": "removeWidget", "args": { "widget": "a12.0" } }`.
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct RemoveWidget {
    /// The widget, by its ID.
    #[serde(with = "wire::annot_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub widget: AnnotId,
}

impl RemoveWidget {
    /// The op that removes `widget`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(widget: AnnotId) -> Self {
        Self { widget }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let form = doc.form()?;
        let field = field_of(&form, &self.widget)?;
        let at = field_object(field)?;
        let widget = self
            .widget
            .as_lamina_id()
            .obj_ref()
            .ok_or_else(|| Error::UnknownAnnotation(self.widget.clone()))?;
        if widget == at || field.widgets.len() < 2 {
            return Err(Error::InvalidOp("the field's only widget: delete the field instead"));
        }
        let index = field
            .widgets
            .iter()
            .position(|w| w.id == self.widget)
            .ok_or_else(|| Error::UnknownAnnotation(self.widget.clone()))?;
        let authored = AuthoredField::new(Some(field.id.clone()), Vec::new(), ModificationClass::Document);
        let pages = field
            .widgets
            .iter()
            .filter(|w| w.id == self.widget)
            .filter_map(|w| w.page.clone())
            .collect();
        let by_place = field.options.len() == field.widgets.len()
            && matches!(field.kind, FieldKind::RadioGroup | FieldKind::CheckBox);
        if by_place {
            drop_option(doc, at, index)?;
        }
        if matches!(field.kind, FieldKind::RadioGroup | FieldKind::CheckBox) {
            let gone = field.widgets.get(index).and_then(|w| w.on_state.clone());
            // A state another widget shares (a check box's one on-state) stays the value.
            let shared = field
                .widgets
                .iter()
                .enumerate()
                .any(|(j, w)| j != index && w.on_state.is_some() && w.on_state == gone);
            // The states after the removed button move up one place with their `/Opt` entries.
            let mut renamed: Vec<(String, String)> = Vec::new();
            if by_place {
                for (j, w) in field.widgets.iter().enumerate().skip(index + 1) {
                    let (Some(state), Some(r)) = (&w.on_state, w.id.as_lamina_id().obj_ref()) else {
                        continue;
                    };
                    if *state == j.to_string() {
                        let to = (j - 1).to_string();
                        rename_state(doc, r, state, &to)?;
                        renamed.push((state.clone(), to));
                    }
                }
            }
            // `/V` and `/DV` follow: the removed button's state goes off, the others' are renamed.
            for (key, value) in [("V", &field.value), ("DV", &field.default_value)] {
                let Some(FieldValue::Button(Some(state))) = value else {
                    continue;
                };
                let now = if gone.as_ref() == Some(state) && !shared {
                    Some("Off".to_owned())
                } else {
                    renamed.iter().find(|(from, _)| from == state).map(|(_, to)| to.clone())
                };
                if let Some(now) = now {
                    edit_dict(doc, at, |d| {
                        d.insert(key, Object::name(&now));
                    })?;
                }
            }
        }
        let all = every_annotation(doc)?;
        remove_annotations(doc, &all, std::slice::from_ref(&self.widget))?;
        edit_list(doc, Some(at), "Kids", |items| {
            items.retain(|i| i.as_ref() != Some(widget));
        })?;
        Ok(Effect {
            pages,
            removed: true,
            authored: vec![authored],
            ..Effect::default()
        })
    }
}

/// Takes entry `index` out of the `/Opt` of the field at `at`.
fn drop_option(doc: &mut laminapdf_model::Document, at: ObjRef, index: usize) -> Result<()> {
    edit_list(doc, Some(at), "Opt", |items| {
        if index < items.len() {
            items.remove(index);
        }
    })
}

/// Renames the on-state `from` of the widget at `w` to `to`: its `/AP /N` and `/D` entries and
/// its `/AS`.
fn rename_state(doc: &mut laminapdf_model::Document, w: ObjRef, from: &str, to: &str) -> Result<()> {
    let Some(mut dict) = object_dict(doc, w)? else {
        return Ok(());
    };
    if dict.get_name("AS").is_some_and(|n| n == from.as_bytes()) {
        dict.insert("AS", Object::name(to));
    }
    let move_key = |states: &mut Dict| {
        if let Some(value) = states.remove(from) {
            states.insert(to, value);
        }
    };
    let (mut ap, ap_ref) = match dict.get("AP").cloned() {
        Some(Object::Dict(d)) => (d, None),
        Some(Object::Ref(r)) => (object_dict(doc, r)?.unwrap_or_default(), Some(r)),
        _ => (Dict::new(), None),
    };
    for key in ["N", "D"] {
        match ap.get(key).cloned() {
            Some(Object::Dict(mut states)) => {
                move_key(&mut states);
                ap.insert(key, Object::Dict(states));
            }
            Some(Object::Ref(r)) => edit_dict(doc, r, move_key)?,
            _ => {}
        }
    }
    match ap_ref {
        Some(r) => doc.cos_mut().edit().set(r, Object::Dict(ap))?,
        None if dict.get("AP").is_some() => {
            dict.insert("AP", Object::Dict(ap));
        }
        None => {}
    }
    doc.cos_mut().edit().set(w, Object::Dict(dict))?;
    Ok(())
}

/// Shows a field in one more place ([E9 plan §2.1]): a radio group's next option, a check box
/// on another page, or the same text, choice or push button field again. The widget is drawn
/// through the field's own style, value and options.
///
/// A radio button's `export` names its on-state when the group names them (a plain name no other
/// button has); a group whose states are places gets the next place and the export value in
/// `/Opt`. A check box's widgets share one on-state, so it takes no export value.
///
/// A field written as one object with its only widget is split first: the field keeps its entries
/// (name, type, flags, value, style) in a new parent, and the widget keeps its place on the page, its
/// appearance and its ID. The new parent's ID is in
/// [`Applied::created_fields`](crate::Applied::created_fields), and the old field ID names the
/// widget alone from then on. The form's `/Fields`, the field's parent, `/CO` and the field lists of
/// actions that named the object follow it.
///
/// On the wire: `{ "op": "addWidget", "args": { "field": "f12.0", "widget": { "page": "p3.0",
/// "rect": { "x0": 72, "y0": 600, "x1": 300, "y1": 620 }, "export": "large" } } }`.
///
/// [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct AddWidget {
    /// The field: a terminal field of the form, by its ID.
    #[serde(with = "wire::field_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub field: FieldId,
    /// The new widget.
    pub widget: WidgetSpec,
    /// Whether to tag the widget when the file has a structure tree: when absent, it is tagged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub tagged: Option<bool>,
}

impl Eq for AddWidget {}

impl AddWidget {
    /// The op that shows `field` again in `widget`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(field: FieldId, widget: WidgetSpec) -> Self {
        Self {
            field,
            widget,
            tagged: None,
        }
    }

    /// What the new widget of a button is: its on-state, and the `/Opt` entry to append.
    fn button(&self, field: &TerminalField) -> Result<(Option<String>, Option<String>)> {
        let export = self.widget.export.as_deref();
        match field.kind {
            FieldKind::CheckBox => {
                if export.is_some() {
                    return Err(Error::InvalidOp(
                        "a check box's widgets share one export value: leave it out",
                    ));
                }
                let state = field.on_states().first().map_or("Yes", |s| *s).to_owned();
                Ok((Some(state), field.options.first().map(|o| o.export.clone())))
            }
            FieldKind::RadioGroup => {
                let place = field.widgets.len().to_string();
                let by_place = !field.options.is_empty();
                if by_place && field.options.len() != field.widgets.len() {
                    return Err(Error::InvalidOp("the group's /Opt doesn't list a value per button"));
                }
                let state = match export {
                    Some(e) if !by_place && plain(e) => e.to_owned(),
                    Some(_) if !by_place => {
                        return Err(Error::InvalidOp(
                            "this group names its states for the export values: give a plain one",
                        ));
                    }
                    _ => place,
                };
                if field.on_states().contains(&state.as_str()) {
                    return Err(Error::InvalidOp(
                        "a radio group's buttons need export values that differ",
                    ));
                }
                let opt = by_place.then(|| export.map_or_else(|| state.clone(), str::to_owned));
                Ok((Some(state), opt))
            }
            _ if export.is_some() => Err(Error::InvalidOp("only buttons have export values")),
            _ => Ok((None, None)),
        }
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
        if field.kind == FieldKind::Signature {
            return Err(Error::FieldIsSignature(self.field.clone()));
        }
        if !self.widget.is_valid() {
            return Err(Error::InvalidOp("a widget's rectangle, border or turn is out of range"));
        }
        let at = field_object(field)?;
        let page = crate::outline::target::page_ref(doc, &self.widget.page)?;
        let (state, opt) = self.button(field)?;
        let merged = field.widgets.len() == 1 && first_widget(field) == Some(at);
        let caption = match field.kind {
            FieldKind::PushButton => first_widget(field).map(|w| mk_caption(doc, w)).transpose()?.flatten(),
            _ => None,
        };
        let action = match (field.kind, first_widget(field)) {
            (FieldKind::PushButton, Some(w)) => object_dict(doc, w)?.and_then(|d| d.get("A").cloned()),
            _ => None,
        };
        let name = field.name.clone();
        let old_id = field.id.clone();
        let chosen = match (&field.value, &state) {
            (Some(FieldValue::Button(Some(v))), Some(s)) if field.kind == FieldKind::CheckBox && v == s => {
                state.clone()
            }
            _ => None,
        };
        let pages = {
            let mut pages = field.pages();
            if !pages.contains(&self.widget.page) {
                pages.push(self.widget.page.clone());
            }
            pages
        };
        // The field object is the parent from here on; a merged field is split to make it so.
        let (parent, created, still_used) = if merged {
            let (new, left) = split(doc, at, &name)?;
            (new, vec![FieldId::object(new)], left)
        } else {
            (at, Vec::new(), Vec::new())
        };
        let mut entries = widget_entries(
            field.kind,
            &self.widget,
            caption.as_deref(),
            chosen.as_deref(),
            page,
            Object::Dict(Dict::new()),
        );
        entries.insert("Parent", Object::Ref(parent));
        if let Some(action) = action {
            entries.insert("A", action);
        }
        let widget = doc.cos_mut().edit().create(Object::Dict(entries))?;
        link(doc, Some(parent), widget)?;
        append_annot(doc, page, widget)?;
        if let Some(opt) = &opt {
            if field.options.is_empty() {
                edit_dict(doc, parent, |d| {
                    d.insert("Opt", Object::Array(vec![text_object(opt)]));
                })?;
            } else {
                edit_list(doc, Some(parent), "Opt", |items| items.push(text_object(opt)))?;
            }
        }
        if self.tagged.unwrap_or(true) {
            tag(doc, &[page], &[widget])?;
        }
        let only = Only {
            widget,
            on_state: state,
        };
        redraw(doc, &FieldId::object(parent), Some(&only), appearances, blobs)?;
        // A field that kept its ID needs no names; one split from its widget has a new ID.
        let names = if merged { vec![name] } else { Vec::new() };
        let authored = AuthoredField::new(Some(old_id), names, ModificationClass::Document);
        Ok(Effect {
            pages,
            created_annotations: vec![AnnotId::object(widget)],
            created_fields: created,
            authored: vec![authored],
            names_still_used: still_used,
            ..Effect::default()
        })
    }
}

/// The first widget's object.
fn first_widget(field: &TerminalField) -> Option<ObjRef> {
    field.widgets.first().and_then(|w| w.id.as_lamina_id().obj_ref())
}

/// The entries that belong to a field and not to its widget.
const FIELD_KEYS: [&str; 17] = [
    "FT", "T", "TU", "TM", "Ff", "V", "DV", "DA", "DS", "Q", "MaxLen", "Opt", "I", "TI", "Lock", "SV", "RV",
];

/// The triggers of a field's `/AA` (ISO 32000-2 Table 199): keystroke, format, validate and
/// calculate. The others (Table 197) are the widget's own.
const FIELD_TRIGGERS: [&str; 4] = ["K", "F", "V", "C"];

/// Splits the field written as one object with its widget: the field's entries go to a new
/// parent that takes the object's place in the form (`/Fields` or its parent's `/Kids`, `/CO`
/// and the action lists that named it); the object stays a widget under it. The field's triggers
/// go with the field, the widget's stay on it. Returns the parent and what still names the object
/// after its lists were rewritten.
fn split(doc: &mut laminapdf_model::Document, at: ObjRef, name: &str) -> Result<(ObjRef, Vec<(String, String)>)> {
    let old_parent = parent_of(doc, at)?;
    let new = doc.cos_mut().edit().create(Object::Dict(Dict::new()))?;
    // The lists that named the object by reference are rewritten first: they may include its own.
    // No name matches: the lists are found by the reference alone.
    let left = clean(doc, "", &[at], Rewrite::Ref(new))?
        .into_iter()
        .map(|(_, holder)| (name.to_owned(), holder))
        .collect();
    let mut widget = object_dict(doc, at)?.ok_or(Error::InvalidOp("the field has no dictionary"))?;
    let mut parent = Dict::new();
    for key in FIELD_KEYS {
        if let Some(value) = widget.remove(key) {
            parent.insert(key, value);
        }
    }
    if let Some(p) = widget.remove("Parent") {
        parent.insert("Parent", p);
    }
    let triggers = match widget.remove("AA") {
        Some(Object::Dict(d)) => d,
        Some(Object::Ref(r)) => object_dict(doc, r)?.unwrap_or_default(),
        _ => Dict::new(),
    };
    let (mut field_aa, mut widget_aa) = (Dict::new(), Dict::new());
    for (key, value) in triggers.iter() {
        let own = FIELD_TRIGGERS.iter().any(|t| t.as_bytes() == key.as_bytes());
        let side = if own { &mut field_aa } else { &mut widget_aa };
        side.insert(key.clone(), value.clone());
    }
    if !field_aa.is_empty() {
        parent.insert("AA", Object::Dict(field_aa));
    }
    if !widget_aa.is_empty() {
        widget.insert("AA", Object::Dict(widget_aa));
    }
    parent.insert("Kids", Object::Array(vec![Object::Ref(at)]));
    doc.cos_mut().edit().set(new, Object::Dict(parent))?;
    widget.insert("Parent", Object::Ref(new));
    doc.cos_mut().edit().set(at, Object::Dict(widget))?;
    let (holder, key) = match old_parent {
        Some(p) => (Some(p), "Kids"),
        None => (None, "Fields"),
    };
    edit_list(doc, holder, key, |items| {
        for item in items.iter_mut().filter(|i| i.as_ref() == Some(at)) {
            *item = Object::Ref(new);
        }
    })?;
    edit_list(doc, None, "CO", |items| {
        for item in items.iter_mut().filter(|i| i.as_ref() == Some(at)) {
            *item = Object::Ref(new);
        }
    })?;
    Ok((new, left))
}
