//! What a creation writes: the plan read from the op and the document, then the objects of the
//! field tree, the widgets and the form's `/DR`, in a fixed order so a replayed log makes the
//! same bytes.

use laminapdf_cos::{Dict, Name, ObjRef, Object, tolerant};
use laminapdf_model::{FieldKind, FieldValue};

use super::create::{CreateField, Made, dict_of, text_object};
use super::draw::Drawing;
use super::names::Place;
use super::spec::{ButtonAction, FieldSpec, SubmitEncoding, WidgetSpec};
use crate::annot::add::intent_space;
use crate::annot::{AnnotColor, Appearances, BorderStyle, IntentSpace, StandardFamily, TextAlign, object_dict};
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::link::append_annot;

/// Whether the file claims PDF/A.
pub(super) fn pdfa_claimed(doc: &laminapdf_model::Document) -> Result<bool> {
    Ok(matches!(doc.xmp()?, laminapdf_model::xmp::PacketState::Parsed(p) if p.pdfa_part().is_some()))
}

/// How one widget looks, with the defaults a kind gives it.
pub(super) struct Look {
    pub(super) background: Option<AnnotColor>,
    pub(super) border: Option<AnnotColor>,
    pub(super) border_width: f64,
}

/// What a creation writes, read before anything is.
pub(super) struct Plan<'a> {
    pub(super) op: &'a CreateField,
    pub(super) kind: FieldKind,
    pub(super) flags: u32,
    pub(super) max_len: Option<u32>,
    /// A button's on-state per widget; empty for any other kind.
    pub(super) states: Vec<String>,
    /// `/Opt`.
    pub(super) opt: Option<Vec<Object>>,
    /// A choice field's options: export value and shown text.
    pub(super) options: Vec<(String, String)>,
    /// The text a text field or combo box shows.
    pub(super) shown: String,
    /// A list box's chosen rows.
    pub(super) selected: Vec<usize>,
    /// `/V`, and the on-state it names for a button.
    pub(super) v: Option<Object>,
    pub(super) on: Option<String>,
    /// `/DV`.
    pub(super) dv: Option<Object>,
    pub(super) family: StandardFamily,
    pub(super) intent: Option<IntentSpace>,
    pub(super) pdfa: bool,
}

/// A value read against its field: the object written, and what it shows.
struct Resolved {
    object: Object,
    shown: String,
    selected: Vec<usize>,
    on: Option<String>,
}

impl<'a> Plan<'a> {
    pub(super) fn new(op: &'a CreateField, doc: &laminapdf_model::Document, pdfa: bool) -> Result<Self> {
        let kind = op.field_kind();
        let (max_len, options) = match &op.kind {
            FieldSpec::Text { max_len, .. } => (*max_len, Vec::new()),
            FieldSpec::ComboBox { options, .. } | FieldSpec::ListBox { options, .. } => (
                None,
                options
                    .iter()
                    .map(|o| (o.export.clone(), o.display.clone().unwrap_or_else(|| o.export.clone())))
                    .collect(),
            ),
            _ => (None, Vec::new()),
        };
        let (states, opt) = buttons(op, &options)?;
        let mut plan = Self {
            op,
            kind,
            flags: op.field_flags(),
            max_len,
            states,
            opt,
            options,
            shown: String::new(),
            selected: Vec::new(),
            v: None,
            on: None,
            dv: None,
            family: op.appearance.family.unwrap_or(StandardFamily::Helvetica),
            intent: intent_space(doc)?,
            pdfa,
        };
        if let Some(value) = &op.value
            && let Some(r) = plan.resolve(value)?
        {
            (plan.v, plan.shown, plan.selected, plan.on) = (Some(r.object), r.shown, r.selected, r.on);
        }
        if let Some(value) = &op.default_value {
            plan.dv = plan.resolve(value)?.map(|r| r.object);
        }
        Ok(plan)
    }

    /// Whether the field and its one widget are one object.
    fn merged(&self) -> bool {
        self.kind != FieldKind::RadioGroup && self.op.widgets.len() == 1
    }

    /// The look of widget `i`: its own, with a push button's raised defaults.
    pub(super) fn look(&self, w: &WidgetSpec) -> Look {
        let push = self.kind == FieldKind::PushButton;
        Look {
            background: w.background.or_else(|| push.then_some(AnnotColor::Gray(0.75))),
            border: w.border_color.or_else(|| push.then_some(AnnotColor::Gray(0.0))),
            border_width: w.border.as_ref().map_or(1.0, |b| b.width),
        }
    }

    /// Reads `value` against the field.
    fn resolve(&self, value: &FieldValue) -> Result<Option<Resolved>> {
        let bad = |reason| Err(Error::FieldValueInvalid { reason });
        let plain = |object, shown: String| Resolved {
            object,
            shown,
            selected: Vec::new(),
            on: None,
        };
        Ok(Some(match (self.kind, value) {
            (_, FieldValue::Clear) => return Ok(None),
            (FieldKind::Text, FieldValue::Text(t)) => {
                if self.max_len.is_some_and(|n| t.chars().count() > n as usize) {
                    return bad("max-len");
                }
                plain(text_object(t), t.clone())
            }
            (FieldKind::CheckBox | FieldKind::RadioGroup, FieldValue::Button(None)) => {
                plain(Object::name("Off"), String::new())
            }
            (FieldKind::CheckBox | FieldKind::RadioGroup, FieldValue::Button(Some(s))) => {
                let at = self.states.iter().position(|x| x == s).or_else(|| {
                    self.op
                        .widgets
                        .iter()
                        .position(|w| w.export.as_deref() == Some(s.as_str()))
                });
                let Some(state) = at.and_then(|i| self.states.get(i).cloned()) else {
                    return bad("state");
                };
                Resolved {
                    object: Object::name(&state),
                    shown: String::new(),
                    selected: Vec::new(),
                    on: Some(state),
                }
            }
            (FieldKind::ComboBox | FieldKind::ListBox, FieldValue::Choice(chosen)) => {
                let (multi, editable) = match &self.op.kind {
                    FieldSpec::ListBox { multi_select, .. } => (*multi_select, false),
                    FieldSpec::ComboBox { editable, .. } => (false, *editable),
                    _ => (false, false),
                };
                if chosen.is_empty() && self.kind == FieldKind::ListBox {
                    return Ok(None);
                }
                if chosen.is_empty() || (chosen.len() > 1 && !multi) {
                    return bad("count");
                }
                let mut selected = Vec::new();
                for c in chosen {
                    match self.options.iter().position(|(export, _)| export == c) {
                        Some(i) => selected.push(i),
                        None if editable => {}
                        None => return bad("option"),
                    }
                }
                let first = chosen.first().cloned().unwrap_or_default();
                let shown = selected
                    .first()
                    .and_then(|&i| self.options.get(i))
                    .map_or(first.clone(), |o| o.1.clone());
                let object = if multi {
                    Object::Array(chosen.iter().map(|c| text_object(c)).collect())
                } else {
                    text_object(&first)
                };
                Resolved {
                    object,
                    shown,
                    selected: if self.kind == FieldKind::ListBox {
                        selected
                    } else {
                        Vec::new()
                    },
                    on: None,
                }
            }
            _ => return bad("kind"),
        }))
    }

    /// `/DA`: the font's resource name, the size and the colour.
    fn default_appearance(&self) -> String {
        let button = matches!(self.kind, FieldKind::CheckBox | FieldKind::RadioGroup);
        let font = if button { "ZaDb" } else { font_resource(self.family) };
        let color = self
            .op
            .appearance
            .color
            .map_or_else(|| "0 g".to_owned(), colour_operator);
        format!("/{font} {} Tf {color}", self.op.appearance.size)
    }

    /// The names of `/DR`'s fonts the field needs.
    fn fonts(&self) -> Vec<&'static str> {
        if matches!(self.kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
            vec!["ZaDb"]
        } else {
            vec![font_resource(self.family)]
        }
    }
}

/// The on-state of each widget of a check box or radio group, and `/Opt` when an export value
/// isn't a plain name (§12.7.5.2.4). With `/Opt` every on-state is the widget's place, as
/// viewers read it; without, each is its export value.
fn buttons(op: &CreateField, _options: &[(String, String)]) -> Result<(Vec<String>, Option<Vec<Object>>)> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s != "Off"
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let exports: Vec<Option<&str>> = match op.field_kind() {
        FieldKind::CheckBox => {
            let first = op.widgets.first().and_then(|w| w.export.as_deref()).unwrap_or("Yes");
            vec![Some(first); op.widgets.len()]
        }
        FieldKind::RadioGroup => op.widgets.iter().map(|w| w.export.as_deref()).collect(),
        _ => return Ok((Vec::new(), None)),
    };
    let named = exports.iter().all(|e| e.is_none_or(plain));
    let states: Vec<String> = if named {
        exports
            .iter()
            .enumerate()
            .map(|(i, e)| e.map_or_else(|| i.to_string(), str::to_owned))
            .collect()
    } else {
        (0..exports.len()).map(|i| i.to_string()).collect()
    };
    let repeats = states
        .iter()
        .enumerate()
        .any(|(i, s)| states.iter().take(i).any(|earlier| earlier == s));
    if op.field_kind() == FieldKind::RadioGroup && repeats {
        return Err(Error::InvalidOp(
            "a radio group's buttons need export values that differ",
        ));
    }
    let opt = (!named).then(|| {
        let first = (op.field_kind() == FieldKind::CheckBox).then_some(1);
        exports
            .iter()
            .zip(&states)
            .take(first.unwrap_or(usize::MAX))
            .map(|(e, s)| text_object(e.unwrap_or(s)))
            .collect()
    });
    Ok((states, opt))
}

/// `/DA`'s resource name for a standard family, as Acrobat names them.
const fn font_resource(family: StandardFamily) -> &'static str {
    match family {
        StandardFamily::Helvetica => "Helv",
        StandardFamily::Times => "TiRo",
        StandardFamily::Courier => "Cour",
    }
}

/// The colour operator of a `/DA` string.
fn colour_operator(c: AnnotColor) -> String {
    match Vec::<f64>::from(c).as_slice() {
        [g] => format!("{g} g"),
        [r, g, b] => format!("{r} {g} {b} rg"),
        [c, m, y, k] => format!("{c} {m} {y} {k} k"),
        _ => "0 g".to_owned(),
    }
}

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

/// Makes sure the form exists and its `/DR` has the fonts the field's `/DA` and the defaults
/// name, and lists `root` in `/Fields` when it is a root field. A form made here has `/Fields`,
/// a default `/DA` and a `/DR` of Helvetica and `ZapfDingbats`; it never sets `/NeedAppearances`.
fn update_form(doc: &mut laminapdf_model::Document, root: Option<ObjRef>, fonts: &[&str]) -> Result<()> {
    let acro_value = doc.catalog()?.get("AcroForm").cloned();
    let existing = match &acro_value {
        Some(v) => tolerant(doc.deref(v))?.and_then(|o| o.as_dict().cloned()),
        None => None,
    };
    let created = existing.is_none();
    let mut acro = existing.unwrap_or_default();
    if created {
        acro.insert("DA", text_object("/Helv 0 Tf 0 g"));
    }
    let mut needed: Vec<&str> = fonts.to_vec();
    if created {
        needed.extend(["Helv", "ZaDb"]);
    }
    // /DR /Font, written where it lives.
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
    let mut fields_ref = None;
    if created {
        acro.insert("Fields", Object::Array(Vec::new()));
    } else if let Some(Object::Ref(r)) = acro.get("Fields") {
        fields_ref = Some(*r);
    }
    if let Some(root) = root {
        if let Some(array) = fields_ref {
            push_to_array(doc, array, Object::Ref(root))?;
        } else {
            let mut list = match acro.get("Fields") {
                Some(Object::Array(items)) => items.clone(),
                _ => Vec::new(),
            };
            list.push(Object::Ref(root));
            acro.insert("Fields", Object::Array(list));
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
    match acro_value {
        Some(Object::Ref(r)) => doc.cos_mut().edit().set(r, Object::Dict(acro))?,
        _ => laminapdf_model::set_catalog_entry(&mut doc.cos_mut().edit(), "AcroForm", Some(Object::Dict(acro)))?,
    }
    Ok(())
}

/// Appends `item` to the array object `array`.
fn push_to_array(doc: &mut laminapdf_model::Document, array: ObjRef, item: Object) -> Result<()> {
    let mut cos = doc.cos_mut().edit();
    let mut items = match cos.get(array)?.as_deref() {
        Some(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    items.push(item);
    Ok(cos.set(array, Object::Array(items))?)
}

/// Lists `child` under `parent`'s `/Kids`, or in the form's `/Fields` for a root field.
fn link(doc: &mut laminapdf_model::Document, parent: Option<ObjRef>, child: ObjRef) -> Result<()> {
    let Some(parent) = parent else {
        return update_form(doc, Some(child), &[]);
    };
    let mut dict = object_dict(doc, parent)?.unwrap_or_default();
    match dict.get("Kids") {
        Some(Object::Ref(array)) => {
            let array = *array;
            return push_to_array(doc, array, Object::Ref(child));
        }
        Some(Object::Array(items)) => {
            let mut items = items.clone();
            items.push(Object::Ref(child));
            dict.insert("Kids", Object::Array(items));
        }
        _ => dict.insert("Kids", Object::Array(vec![Object::Ref(child)])),
    }
    Ok(doc.cos_mut().edit().set(parent, Object::Dict(dict))?)
}

/// Writes the field, its widgets and what the form needs.
pub(super) fn write(
    plan: &Plan<'_>,
    doc: &mut laminapdf_model::Document,
    place: &Place,
    pages: &[ObjRef],
    drawing: &Drawing,
    appearances: Option<&dyn Appearances>,
    blobs: &BlobStore,
) -> Result<Made> {
    update_form(doc, None, &plan.fonts())?;
    let mut parent = place.parent;
    for name in &place.missing {
        let mut group = dict_of([("T", text_object(name)), ("Kids", Object::Array(Vec::new()))]);
        if let Some(p) = parent {
            group.insert("Parent", Object::Ref(p));
        }
        let made = doc.cos_mut().edit().create(Object::Dict(group))?;
        link(doc, parent, made)?;
        parent = Some(made);
    }
    let mut drawn = Vec::new();
    let mut embedded: Vec<ObjRef> = Vec::new();
    for (w, state) in plan
        .op
        .widgets
        .iter()
        .zip(plan.states.iter().map(Some).chain(std::iter::repeat(None)))
    {
        let (ap, fonts) = drawing.write(plan, doc, appearances, blobs, w, state.map(String::as_str))?;
        drawn.push((w, state.map(String::as_str), ap));
        embedded.extend(fonts);
    }
    let mut field = field_dict(plan, &place.leaf, parent);
    let made = if plan.merged() {
        let (Some((w, state, ap)), Some(page)) = (drawn.pop(), pages.first()) else {
            return Err(Error::InvalidOp("a field needs a widget"));
        };
        for (key, value) in widget_dict(plan, w, state, *page, ap).iter() {
            field.insert(key.clone(), value.clone());
        }
        let r = doc.cos_mut().edit().create(Object::Dict(field))?;
        link(doc, parent, r)?;
        Made {
            field: r,
            widgets: vec![r],
        }
    } else {
        let r = doc.cos_mut().edit().create(Object::Dict(field.clone()))?;
        link(doc, parent, r)?;
        let mut kids = Vec::new();
        for ((w, state, ap), page) in drawn.into_iter().zip(pages) {
            let mut widget = widget_dict(plan, w, state, *page, ap);
            widget.insert("Parent", Object::Ref(r));
            kids.push(doc.cos_mut().edit().create(Object::Dict(widget))?);
        }
        field.insert("Kids", Object::Array(kids.iter().copied().map(Object::Ref).collect()));
        doc.cos_mut().edit().set(r, Object::Dict(field))?;
        Made {
            field: r,
            widgets: kids,
        }
    };
    for (w, page) in made.widgets.iter().zip(pages) {
        append_annot(doc, *page, *w)?;
    }
    super::super::appearance::add_to_dr(doc, &embedded)?;
    Ok(made)
}

/// The entries of the terminal field.
fn field_dict(plan: &Plan<'_>, leaf: &str, parent: Option<ObjRef>) -> Dict {
    let ft = match plan.kind {
        FieldKind::Text => "Tx",
        FieldKind::ComboBox | FieldKind::ListBox => "Ch",
        _ => "Btn",
    };
    let mut d = dict_of([("FT", Object::name(ft)), ("T", text_object(leaf))]);
    if let Some(p) = parent {
        d.insert("Parent", Object::Ref(p));
    }
    // Written even at 0 under a parent, so the field never inherits its flags.
    if plan.flags != 0 || parent.is_some() {
        d.insert("Ff", Object::Integer(i64::from(plan.flags)));
    }
    if let Some(tip) = &plan.op.tooltip {
        d.insert("TU", text_object(tip));
    }
    d.insert("DA", text_object(&plan.default_appearance()));
    let q = match plan.op.appearance.align {
        TextAlign::Left => 0,
        TextAlign::Center => 1,
        TextAlign::Right => 2,
    };
    if q != 0 && plan.kind != FieldKind::PushButton {
        d.insert("Q", Object::Integer(q));
    }
    if let Some(n) = plan.max_len {
        d.insert("MaxLen", Object::Integer(i64::from(n)));
    }
    if let Some(opt) = &plan.opt {
        d.insert("Opt", Object::Array(opt.clone()));
    } else if matches!(plan.kind, FieldKind::ComboBox | FieldKind::ListBox) {
        let items = plan
            .options
            .iter()
            .map(|(export, display)| {
                if export == display {
                    text_object(export)
                } else {
                    Object::Array(vec![text_object(export), text_object(display)])
                }
            })
            .collect();
        d.insert("Opt", Object::Array(items));
    }
    if let Some(v) = &plan.v {
        d.insert("V", v.clone());
    }
    if let Some(dv) = &plan.dv {
        d.insert("DV", dv.clone());
    }
    if plan.kind == FieldKind::ListBox && !plan.selected.is_empty() {
        let mut chosen = plan.selected.clone();
        chosen.sort_unstable();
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
    d
}

/// The entries of widget `i`.
fn widget_dict(plan: &Plan<'_>, w: &WidgetSpec, state: Option<&str>, page: ObjRef, ap: Object) -> Dict {
    let look = plan.look(w);
    let mut d = dict_of([
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Widget")),
        ("Rect", crate::annot::add::rect_object(&w.rect)),
        ("P", Object::Ref(page)),
        ("F", Object::Integer(if w.print { 4 } else { 0 })),
    ]);
    let colour = |c: AnnotColor| Object::Array(Vec::<f64>::from(c).into_iter().map(Object::Real).collect());
    let mut mk = Dict::new();
    if let Some(c) = look.border {
        mk.insert("BC", colour(c));
    }
    if let Some(c) = look.background {
        mk.insert("BG", colour(c));
    }
    if w.rotation != 0 {
        mk.insert("R", Object::Integer(i64::from(w.rotation)));
    }
    match (&plan.op.kind, plan.kind) {
        (FieldSpec::PushButton { caption, .. }, _) => mk.insert("CA", text_object(caption)),
        (_, FieldKind::CheckBox) => mk.insert("CA", text_object("4")),
        (_, FieldKind::RadioGroup) => mk.insert("CA", text_object("l")),
        _ => {}
    }
    if !mk.is_empty() {
        d.insert("MK", Object::Dict(mk));
    }
    if w.border.is_some() || plan.kind == FieldKind::PushButton {
        let border = w.border.clone().unwrap_or(crate::annot::Border::solid(1.0));
        let mut bs = dict_of([("Type", Object::name("Border")), ("W", Object::number(border.width))]);
        match &border.style {
            BorderStyle::Dashed { pattern } => {
                bs.insert("S", Object::name("D"));
                bs.insert(
                    "D",
                    Object::Array(pattern.iter().copied().map(Object::number).collect()),
                );
            }
            _ => bs.insert("S", Object::name("S")),
        }
        d.insert("BS", Object::Dict(bs));
    }
    d.insert("AP", ap);
    if matches!(plan.kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
        let on = plan.on.as_deref().filter(|s| Some(*s) == state);
        d.insert("AS", Object::name(on.unwrap_or("Off")));
    }
    if let FieldSpec::PushButton {
        action: Some(action), ..
    } = &plan.op.kind
    {
        d.insert("A", Object::Dict(action_dict(action)));
    }
    d
}

/// A push button's `/A`.
fn action_dict(action: &ButtonAction) -> Dict {
    let names = |fields: &[String]| Object::Array(fields.iter().map(|f| text_object(f)).collect());
    match action {
        ButtonAction::ResetForm { fields, include } => {
            let mut a = dict_of([("S", Object::name("ResetForm"))]);
            if !fields.is_empty() {
                a.insert("Fields", names(fields));
                if !include {
                    a.insert(
                        "Flags",
                        Object::Integer(i64::from(laminapdf_model::SubmitFlags::EXCLUDE)),
                    );
                }
            }
            a
        }
        ButtonAction::SubmitForm {
            url,
            format,
            fields,
            include,
        } => {
            use laminapdf_model::SubmitFlags as F;
            let file = dict_of([
                ("Type", Object::name("Filespec")),
                ("FS", Object::name("URL")),
                (
                    "F",
                    Object::String(laminapdf_cos::PdfString::literal(url.as_bytes().to_vec())),
                ),
            ]);
            let mut flags = match format {
                SubmitEncoding::Fdf => 0,
                SubmitEncoding::Xfdf => F::XFDF,
                SubmitEncoding::Html => F::EXPORT_FORMAT,
                SubmitEncoding::Pdf => F::SUBMIT_PDF,
            };
            let mut a = dict_of([("S", Object::name("SubmitForm")), ("F", Object::Dict(file))]);
            if !fields.is_empty() {
                a.insert("Fields", names(fields));
                if !include {
                    flags |= F::EXCLUDE;
                }
            }
            if flags != 0 {
                a.insert("Flags", Object::Integer(i64::from(flags)));
            }
            a
        }
    }
}

/// Puts the new widgets into the structure tree of a tagged file: a `Form` element each,
/// holding an object reference to the widget (ISO 14289-1 §7.18.4).
pub(super) fn tag(doc: &mut laminapdf_model::Document, pages: &[ObjRef], widgets: &[ObjRef]) -> Result<()> {
    let mut done: Vec<ObjRef> = Vec::new();
    for page in pages {
        if done.contains(page) {
            continue;
        }
        done.push(*page);
        let here: Vec<ObjRef> = widgets
            .iter()
            .zip(pages)
            .filter(|(_, p)| *p == page)
            .map(|(w, _)| *w)
            .collect();
        crate::annot::tags::tag_as(doc, *page, &here, &[], "Form")?;
    }
    Ok(())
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
