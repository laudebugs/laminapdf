//! What a creation writes: the plan read from the op and the document, then the objects of the
//! field tree, the widgets and the form's `/DR`, in a fixed order so a replayed log makes the
//! same bytes.

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{AnnotFlags, FieldKind, FieldValue};

use super::create::{CreateField, Made, dict_of, text_object};
use super::draw::Drawing;
use super::form_tree::{ensure_form, link, signatures_exist};
use super::names::Place;
use super::signature::{Owned, write_lock, write_seed};
use super::spec::{ButtonAction, FieldSpec, FieldTextStyle, SubmitEncoding, WidgetSpec};
use crate::annot::add::intent_space;
use crate::annot::{AnnotColor, Appearances, BorderStyle, IntentSpace, StandardFamily};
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

impl Look {
    /// The look of widget `w` of a field of `kind`: its own, with a push button's raised defaults.
    pub(super) fn for_widget(kind: FieldKind, w: &WidgetSpec) -> Self {
        let push = kind == FieldKind::PushButton;
        // An empty signature box has a black border, so it shows where to sign.
        let signature = kind == FieldKind::Signature;
        Self {
            background: w.background.or_else(|| push.then_some(AnnotColor::Gray(0.75))),
            border: w
                .border_color
                .or_else(|| (push || signature).then_some(AnnotColor::Gray(0.0))),
            border_width: w.border.as_ref().map_or(1.0, |b| b.width),
        }
    }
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
        let (states, opt) = buttons(op)?;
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
        Look::for_widget(self.kind, w)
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
        da_string(
            matches!(self.kind, FieldKind::CheckBox | FieldKind::RadioGroup),
            &self.op.appearance,
        )
    }

    /// The names of `/DR`'s fonts the field needs.
    fn fonts(&self) -> Vec<&'static str> {
        if self.kind == FieldKind::Signature {
            Vec::new()
        } else if matches!(self.kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
            vec!["ZaDb"]
        } else {
            vec![font_resource(self.family)]
        }
    }
}

/// `/DA`'s string for `style`: the font's resource name (`ZaDb` for a button), the size and the
/// colour.
pub(super) fn da_string(button: bool, style: &FieldTextStyle) -> String {
    let family = style.family.unwrap_or(StandardFamily::Helvetica);
    let font = if button { "ZaDb" } else { font_resource(family) };
    let color = style.color.map_or_else(|| "0 g".to_owned(), colour_operator);
    format!("/{font} {} Tf {color}", style.size)
}

/// `/Opt`'s entries for a choice field's options (export value, shown text): a plain string
/// when both are the same, else a pair.
pub(super) fn opt_items(options: &[(String, String)]) -> Vec<Object> {
    options
        .iter()
        .map(|(export, display)| {
            if export == display {
                text_object(export)
            } else {
                Object::Array(vec![text_object(export), text_object(display)])
            }
        })
        .collect()
}

/// Whether `s` can name an on-state: a short name that isn't `Off`.
pub(super) fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s != "Off"
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The on-state of each widget of a check box or radio group, and `/Opt` when an export value
/// isn't a plain name (§12.7.5.2.4). The widgets of a check box share one on-state, and `/Opt`
/// holds its export value once for each widget (Table 227). A radio group's on-states are its export values; when any isn't
/// a plain name they are all the widget's place, as viewers read them, and `/Opt` holds one
/// export value per widget.
fn buttons(op: &CreateField) -> Result<(Vec<String>, Option<Vec<Object>>)> {
    let kind = op.field_kind();
    if kind == FieldKind::CheckBox {
        let first = op.widgets.first().and_then(|w| w.export.as_deref()).unwrap_or("Yes");
        let state = if plain(first) { first } else { "0" };
        let opt = (!plain(first)).then(|| vec![text_object(first); op.widgets.len()]);
        return Ok((vec![state.to_owned(); op.widgets.len()], opt));
    }
    if kind != FieldKind::RadioGroup {
        return Ok((Vec::new(), None));
    }
    let exports: Vec<Option<&str>> = op.widgets.iter().map(|w| w.export.as_deref()).collect();
    let named = exports.iter().all(|e| e.is_none_or(plain));
    let states: Vec<String> = exports
        .iter()
        .enumerate()
        .map(|(i, e)| match e {
            Some(e) if named => (*e).to_owned(),
            _ => i.to_string(),
        })
        .collect();
    let repeats = states
        .iter()
        .enumerate()
        .any(|(i, s)| states.iter().take(i).any(|earlier| earlier == s));
    if repeats {
        return Err(Error::InvalidOp(
            "a radio group's buttons need export values that differ",
        ));
    }
    let opt = (!named).then(|| {
        exports
            .iter()
            .zip(&states)
            .map(|(e, s)| text_object(e.unwrap_or(s)))
            .collect()
    });
    Ok((states, opt))
}

/// `/DA`'s resource name for a standard family, as Acrobat names them.
pub(super) const fn font_resource(family: StandardFamily) -> &'static str {
    match family {
        StandardFamily::Helvetica => "Helv",
        StandardFamily::Times => "TiRo",
        StandardFamily::Courier => "Cour",
    }
}

/// The colour operator of a `/DA` string.
pub(super) fn colour_operator(c: AnnotColor) -> String {
    match Vec::<f64>::from(c).as_slice() {
        [g] => format!("{g} g"),
        [r, g, b] => format!("{r} {g} {b} rg"),
        [c, m, y, k] => format!("{c} {m} {y} {k} k"),
        _ => "0 g".to_owned(),
    }
}

/// Creates the non-terminal fields `place` is missing, each under the one before, and returns
/// the deepest (the existing parent when none is missing; `None` for the form's root).
pub(super) fn make_groups(doc: &mut laminapdf_model::Document, place: &Place) -> Result<Option<ObjRef>> {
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
    Ok(parent)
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
    ensure_form(doc, &plan.fonts())?;
    let parent = make_groups(doc, place)?;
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
    let mut field = field_dict(plan, place, parent);
    if let FieldSpec::Signature { lock, seed } = &plan.op.kind {
        if let Some(lock) = lock {
            field.insert("Lock", write_lock(doc, &Owned::default(), lock)?);
        }
        if let Some(seed) = seed {
            field.insert("SV", write_seed(doc, &Owned::default(), seed)?);
        }
        signatures_exist(doc)?;
    }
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

/// What a field of `kind` holds when it has no value, written where a parent's value would
/// otherwise be inherited.
pub(super) fn empty_value(kind: FieldKind) -> Object {
    match kind {
        FieldKind::CheckBox | FieldKind::RadioGroup => Object::name("Off"),
        FieldKind::ListBox => Object::Array(Vec::new()),
        _ => text_object(""),
    }
}

/// The entries of the terminal field. `place.inherits` names the inheritable entries of the
/// parents above it, which the field overrides where it can: a field's own `/Q`, `/V` and `/DV`
/// win over a parent's (§12.7.4.1), and `/MaxLen` has no value that means "none".
fn field_dict(plan: &Plan<'_>, place: &Place, parent: Option<ObjRef>) -> Dict {
    let leaf = place.leaf.as_str();
    let inherits = |key: &str| place.inherits.iter().any(|k| k == key);
    let ft = match plan.kind {
        FieldKind::Text => "Tx",
        FieldKind::ComboBox | FieldKind::ListBox => "Ch",
        FieldKind::Signature => "Sig",
        _ => "Btn",
    };
    let signature = plan.kind == FieldKind::Signature;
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
    if !signature {
        d.insert("DA", text_object(&plan.default_appearance()));
    }
    let q = plan.op.appearance.quadding();
    if (q != 0 || inherits("Q")) && !matches!(plan.kind, FieldKind::PushButton | FieldKind::Signature) {
        d.insert("Q", Object::Integer(q));
    }
    if let Some(n) = plan.max_len {
        d.insert("MaxLen", Object::Integer(i64::from(n)));
    }
    if let Some(opt) = &plan.opt {
        d.insert("Opt", Object::Array(opt.clone()));
    } else if matches!(plan.kind, FieldKind::ComboBox | FieldKind::ListBox) {
        d.insert("Opt", Object::Array(opt_items(&plan.options)));
    }
    let holds_value = !matches!(plan.kind, FieldKind::PushButton | FieldKind::Signature);
    for (key, value) in [("V", &plan.v), ("DV", &plan.dv)] {
        match value {
            Some(v) => d.insert(key, v.clone()),
            None if holds_value && inherits(key) => d.insert(key, empty_value(plan.kind)),
            None => {}
        }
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
    let caption = match &plan.op.kind {
        FieldSpec::PushButton { caption, .. } => Some(caption.as_str()),
        _ => None,
    };
    let on = plan.on.as_deref().filter(|s| Some(*s) == state);
    let mut d = widget_entries(plan.kind, w, caption, on, page, ap);
    if let FieldSpec::PushButton {
        action: Some(action), ..
    } = &plan.op.kind
    {
        d.insert("A", Object::Dict(action_dict(action)));
    }
    d
}

/// The entries of a widget of a field of `kind`: its place, look, border and appearance. A
/// button's `/AS` is `on` (its on-state) when it is the chosen one, else `Off`; `caption` is a
/// push button's text.
pub(super) fn widget_entries(
    kind: FieldKind,
    w: &WidgetSpec,
    caption: Option<&str>,
    on: Option<&str>,
    page: ObjRef,
    ap: Object,
) -> Dict {
    let look = Look::for_widget(kind, w);
    let mut d = dict_of([
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Widget")),
        ("Rect", crate::annot::add::rect_object(&w.rect)),
        ("P", Object::Ref(page)),
        ("F", Object::Integer(widget_flags(kind, w))),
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
    match (caption, kind) {
        (Some(caption), _) => mk.insert("CA", text_object(caption)),
        (None, FieldKind::CheckBox) => mk.insert("CA", text_object("4")),
        (None, FieldKind::RadioGroup) => mk.insert("CA", text_object("l")),
        _ => {}
    }
    if !mk.is_empty() {
        d.insert("MK", Object::Dict(mk));
    }
    if w.border.is_some() || kind == FieldKind::PushButton {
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
    // An invisible signature has no appearance to draw.
    if !matches!(ap, Object::Null) {
        d.insert("AP", ap);
    }
    if matches!(kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
        d.insert("AS", Object::name(on.unwrap_or("Off")));
    }
    d
}

/// A widget's `/F`: `Print` when it prints, and `Locked` (bit 8) for a signature, as Acrobat and
/// pyHanko write one, so a viewer doesn't let the user delete or move it by hand.
fn widget_flags(kind: FieldKind, w: &WidgetSpec) -> i64 {
    let print = if w.print { AnnotFlags::PRINT } else { 0 };
    let locked = if kind == FieldKind::Signature {
        AnnotFlags::LOCKED
    } else {
        0
    };
    i64::from(print | locked)
}

/// A push button's `/A`.
pub(super) fn action_dict(action: &ButtonAction) -> Dict {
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
