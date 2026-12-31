//! Copy on write along the draw path (E12 plan §3.3): a Form `XObject` a mark reaches is edited
//! in a copy made for that one drawing, never in place, since another page or another drawing
//! on the same page may show it where no mark reaches.
//!
//! The copy is the form's content written into the page's own content in place of its `Do`
//! (ISO 32000-2 §8.10.1: `q`, the form's `/Matrix`, its `/BBox` as a clip, the content, `Q`),
//! each resource it names entered in the page's own resources under a fresh name. A form drawn
//! twice is copied once per `Do`; a form inside the copy is copied in its turn when a mark
//! reaches it. Copied into the page, its text is laid out with the page's text (§3.2), so every
//! rule the layout applies to the page's lines applies to the form's too.
//!
//! What can't be copied without changing what the page shows is refused (`redaction-incomplete`):
//! a transparency group drawn with transparency or holding any, a form with structure (its marked
//! content belongs to the structure tree through the form), a form that draws itself (a reader
//! skips the inner drawing, but in the page it would draw the original, marked text and all), a
//! reference or proxy form, content that closes what it didn't open or leaves a text object or
//! marked content open, a form whose resources lend to another form or Type 3 font with none of
//! its own, and an inline image naming a colour space the form's resources
//! hold. A PostScript `XObject` on the page goes, since nothing can say what it draws.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOp, ContentOps, ContentOwner, Operator, PageContentWriter};
use laminapdf_cos::{Dict, Name, ObjRef, Object, Stream, tolerant};
use laminapdf_model::{BlendMode, Kind, LaminaPdfId, Matrix, PageFrame, UserSpaceRect};

use super::super::SelectionWarning;
use super::super::geometry::{overlaps, rect_quad};
use super::super::relay::{V, lines};
use super::{MarkQuad, Read, Work, mark_quads, read};
use crate::annot::{Redact, RedactArea};
use crate::error::{Error, Result};
use crate::sanitise::walk::Budget;

/// The refusal of a form a mark reaches on page `index` that can't be copied.
const fn cant_copy(index: usize) -> Error {
    Error::RedactionIncomplete {
        page: index,
        reason: "a mark reaches into a form that can't be copied",
    }
}

/// The most forms one page may have copied into it: far past what a page draws under its marks,
/// and an end to forms that draw the next form many times over.
const MAX_COPIES: usize = 1024;

/// The resource categories whose names an operator gives (ISO 32000-2 §7.8.3, Table 34).
const CATEGORIES: [&str; 7] = [
    "XObject",
    "Font",
    "ExtGState",
    "Shading",
    "Pattern",
    "ColorSpace",
    "Properties",
];

/// What applying must copy into page `index` before its text can be laid out again: the form
/// drawings (by position in [`ContentOps::objects`]) a mark reaches, or whose text shares a
/// visual line with a glyph a mark takes (so it moves with the line), and the PostScript
/// `XObject`s the page draws.
pub(super) struct Reached {
    pub(super) forms: BTreeSet<usize>,
    pub(super) postscript: BTreeSet<usize>,
}

impl Reached {
    pub(super) fn is_empty(&self) -> bool {
        self.forms.is_empty() && self.postscript.is_empty()
    }
}

/// The `XObject` stream `Do` names in `resources`, with its object.
fn xobject(doc: &laminapdf_model::Document, resources: Option<&Dict>, name: &Name) -> Result<Option<(ObjRef, Stream)>> {
    let Some(value) = resources.and_then(|r| r.get("XObject")) else {
        return Ok(None);
    };
    let Some(entries) = tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()) else {
        return Ok(None);
    };
    let Some(Object::Ref(r)) = entry(&entries, name).cloned() else {
        return Ok(None);
    };
    Ok(match tolerant(doc.object(r.num))?.as_deref() {
        Some(Object::Stream(s)) => Some((r, s.clone())),
        _ => None,
    })
}

/// The value `name` has in `dict`; names are compared as bytes, since they needn't be UTF-8.
pub(super) fn entry<'d>(dict: &'d Dict, name: &Name) -> Option<&'d Object> {
    dict.iter().find(|(key, _)| *key == name).map(|(_, value)| value)
}

/// The name a `Do` operator draws.
fn do_name(op: &ContentOp) -> Option<&Name> {
    match op.operands().first() {
        Some(Object::Name(n)) if op.operator().keyword() == b"Do" => Some(n),
        _ => None,
    }
}

/// The form drawings and PostScript `XObject`s of the page `read` that applying must copy or
/// drop first (see [`Reached`]).
pub(super) fn reached(
    doc: &laminapdf_model::Document,
    resources: Option<&Dict>,
    read: &Read,
    quads: &[MarkQuad],
    taken: &BTreeSet<usize>,
    work: &Work,
) -> Result<Reached> {
    let ir = &read.ir;
    let owners = crate::content::object_owners(ir);
    let mut forms = BTreeSet::new();
    let mut postscript = BTreeSet::new();
    for (index, object) in ir.objects().iter().enumerate() {
        work.spend(quads.len())?;
        match object.kind() {
            ContentObjectKind::Form => {
                if let Some(b) = object.bounds()
                    && quads
                        .iter()
                        .any(|m| overlaps(&rect_quad(super::super::relay::rect(&b)), &m.quad))
                {
                    forms.insert(index);
                }
            }
            ContentObjectKind::XObject => {
                let op = ir.operators().get(object.operators().start);
                if let Some(name) = op.and_then(do_name)
                    && let Some((_, stream)) = xobject(doc, resources, name)?
                    && stream.dict.get_name("Subtype") == Some(b"PS".as_slice())
                {
                    postscript.insert(index);
                }
            }
            _ => {}
        }
    }
    // The drawing of each glyph a form shows: the `Do` of the page's content that ran it.
    let shows = ir.show_places();
    let form_of = |g: usize| -> Option<usize> {
        let glyph = read.text.glyphs.get(g)?;
        let place = shows.get(usize::try_from(glyph.show).ok()?)?;
        if !place.in_form {
            return None;
        }
        owners.get(place.operator?).copied().flatten()
    };
    let placed: Vec<lines::Placed> = read
        .text
        .glyphs
        .iter()
        .map(|g| lines::Placed {
            origin: [g.origin.x, g.origin.y],
            advance: [g.advance.0, g.advance.1],
            size: g.size,
        })
        .collect();
    work.spend(placed.len())?;
    for line in lines::visual_lines(&placed) {
        if line.iter().any(|g| taken.contains(g)) {
            forms.extend(line.iter().filter_map(|&g| form_of(g)));
        }
    }
    work.spend(taken.len())?;
    forms.extend(taken.iter().filter_map(|&g| form_of(g)));
    forms.retain(|&i| ir.objects().get(i).is_some_and(|o| o.kind() == ContentObjectKind::Form));
    Ok(Reached { forms, postscript })
}

/// What copying forms into a page wrote: the form objects it copied, and the clips it kept,
/// as four corners in the page's default user space.
#[derive(Default)]
pub(super) struct Copied {
    pub(super) originals: BTreeSet<u32>,
    pub(super) clips: Vec<[V; 4]>,
}

/// The page's names, and the fresh ones handed out: no name the page's resources hold or its
/// content gives as an operand is reused.
struct Names {
    used: BTreeSet<Name>,
    next: usize,
    /// The entries to add to the page's own resources.
    added: BTreeMap<(&'static str, Name), Object>,
    /// The name each object entered by reference got, so a second copy reuses it.
    by_object: BTreeMap<(&'static str, u32), Name>,
}

impl Names {
    fn new(doc: &laminapdf_model::Document, resources: Option<&Dict>, ir: &ContentOps) -> Result<Self> {
        fn collect(object: &Object, names: &mut BTreeSet<Name>) {
            match object {
                Object::Name(name) => {
                    names.insert(name.clone());
                }
                Object::Array(items) => items.iter().for_each(|item| collect(item, names)),
                Object::Dict(dict) => dict.iter().for_each(|(_, value)| collect(value, names)),
                _ => {}
            }
        }
        let mut used = BTreeSet::new();
        for op in ir.operators() {
            op.operands().iter().for_each(|o| collect(o, &mut used));
        }
        for category in CATEGORIES {
            if let Some(entries) = category_of(doc, resources, category)? {
                used.extend(entries.iter().map(|(name, _)| name.clone()));
            }
        }
        Ok(Self {
            used,
            next: 0,
            added: BTreeMap::new(),
            by_object: BTreeMap::new(),
        })
    }

    /// A name no one uses yet.
    fn fresh(&mut self) -> Name {
        loop {
            self.next += 1;
            let name = Name::from(format!("Rd{}", self.next).as_str());
            if self.used.insert(name.clone()) {
                return name;
            }
        }
    }

    /// The page's name for `value` in `category`: the one an earlier copy gave the same object,
    /// or a fresh one (a direct value always gets a fresh one).
    fn enter(&mut self, category: &'static str, value: Object) -> Name {
        let object = value.as_ref().map(|r| (category, r.num));
        if let Some(name) = object.and_then(|key| self.by_object.get(&key)) {
            return name.clone();
        }
        let name = self.fresh();
        if let Some(key) = object {
            self.by_object.insert(key, name.clone());
        }
        self.added.insert((category, name.clone()), value);
        name
    }
}

/// The entries of resource category `category`, read through references.
fn category_of(doc: &laminapdf_model::Document, resources: Option<&Dict>, category: &str) -> Result<Option<Dict>> {
    let Some(value) = resources.and_then(|r| r.get(category)) else {
        return Ok(None);
    };
    Ok(tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()))
}

/// A form's dictionary entries as copying reads them.
struct Form {
    object: ObjRef,
    matrix: Matrix,
    bbox: UserSpaceRect,
    /// Its own resources; `None` when it reads its caller's (§7.8.3).
    resources: Option<Dict>,
    optional: Option<Object>,
    group: bool,
}

/// Reads the form `object`, refusing what can't be copied.
fn form(doc: &laminapdf_model::Document, object: ObjRef, stream: &Stream, index: usize) -> Result<Form> {
    let refuse = || cant_copy(index);
    let dict = &stream.dict;
    // `n` numbers, each read through a reference; `None` when the key is absent.
    let numbers = |key: &str, n: usize| -> Result<Option<Vec<f64>>> {
        let Some(value) = dict.get(key) else { return Ok(None) };
        let resolved = tolerant(doc.cos().deref(value))?.ok_or_else(refuse)?;
        let items = resolved.as_array().filter(|i| i.len() == n).ok_or_else(refuse)?;
        let mut out = Vec::with_capacity(n);
        for item in items {
            out.push(
                tolerant(doc.cos().deref(item))?
                    .and_then(|v| v.as_f64())
                    .ok_or_else(refuse)?,
            );
        }
        Ok(Some(out))
    };
    // A reference or proxy form draws what another file holds; a form with structure has
    // marked content the structure tree reaches through the form.
    let kept_out = ["Ref", "OPI", "StructParent", "StructParents"];
    let form_type_one = dict
        .get("FormType")
        .is_none_or(|v| v.as_f64().is_some_and(|t| (t - 1.0).abs() < f64::EPSILON));
    if kept_out.iter().any(|k| dict.get(k).is_some()) || !form_type_one {
        return Err(refuse());
    }
    let bbox = numbers("BBox", 4)?.ok_or_else(refuse)?;
    let [x0, y0, x1, y1] = bbox.as_slice() else {
        return Err(refuse());
    };
    let matrix = match numbers("Matrix", 6)? {
        Some(values) => Matrix::from_slice(&values).ok_or_else(refuse)?,
        None => Matrix::IDENTITY,
    };
    let resources = match dict.get("Resources") {
        Some(value) => Some(
            tolerant(doc.cos().deref(value))?
                .and_then(|o| o.as_dict().cloned())
                .ok_or_else(refuse)?,
        ),
        None => None,
    };
    Ok(Form {
        object,
        matrix,
        bbox: UserSpaceRect::from_corners(*x0, *y0, *x1, *y1),
        resources,
        optional: dict.get("OC").cloned(),
        group: dict.get("Group").is_some(),
    })
}

/// Whether the graphics state parameter dictionary `value` leaves drawing opaque: no constant
/// alpha below 1, no blend mode but `Normal` (or `Compatible`), no soft mask, no alpha source.
fn opaque_state(doc: &laminapdf_model::Document, value: &Object) -> Result<bool> {
    let Some(dict) = tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()) else {
        return Ok(false);
    };
    for (key, value) in dict.iter() {
        let value = tolerant(doc.cos().deref(value))?;
        let neutral = match key.as_bytes() {
            b"CA" | b"ca" => value.and_then(|v| v.as_f64()) == Some(1.0),
            b"BM" => {
                matches!(value.as_deref(), Some(Object::Name(n)) if matches!(n.as_bytes(), b"Normal" | b"Compatible"))
            }
            b"SMask" => matches!(value.as_deref(), Some(Object::Name(n)) if n.as_bytes() == b"None"),
            b"AIS" => matches!(value.as_deref(), Some(Object::Bool(false))),
            _ => true,
        };
        if !neutral {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The form's content with each name it gives renamed to the page's name for the same resource,
/// wrapped as drawing the form does: `q`, its matrix, its box as a clip when what it draws reaches
/// past it, its optional content, the content closed, `Q`.
struct Writing<'a> {
    doc: &'a laminapdf_model::Document,
    index: usize,
    names: &'a mut Names,
}

impl Writing<'_> {
    const fn refuse(&self) -> Error {
        cant_copy(self.index)
    }

    /// The operand an operator names a resource by, and its category.
    const fn named(keyword: &[u8]) -> Option<(&'static str, bool)> {
        // (category, whether the name is the last operand rather than the first)
        match keyword {
            b"Do" => Some(("XObject", false)),
            b"Tf" => Some(("Font", false)),
            b"gs" => Some(("ExtGState", false)),
            b"sh" => Some(("Shading", false)),
            b"CS" | b"cs" => Some(("ColorSpace", false)),
            // `sc` and `SC` take no pattern by the standard, but lenient readers paint one.
            b"SCN" | b"scn" | b"SC" | b"sc" => Some(("Pattern", true)),
            b"BDC" | b"DP" => Some(("Properties", false)),
            _ => None,
        }
    }

    /// `op` with the resource it names renamed for the page; `None` operands untouched.
    fn renamed(&mut self, op: &ContentOp, form: &Form, entries: &BTreeMap<&'static str, Dict>) -> ContentOp {
        let keyword = op.operator().keyword().to_vec();
        if op.inline_image().is_some() {
            // `inline_names` refused an image naming one of the form's colour spaces.
            return op.clone();
        }
        let Some((category, last)) = Self::named(&keyword) else {
            return op.clone();
        };
        let mut operands = op.operands().to_vec();
        let at = match (keyword.as_slice(), last) {
            (b"BDC" | b"DP", _) => 1,
            (_, true) => operands.len().saturating_sub(1),
            _ => 0,
        };
        let Some(Object::Name(name)) = operands.get(at).cloned() else {
            return op.clone();
        };
        if form.resources.is_none() {
            // It reads the page's resources, as the copy will.
            return op.clone();
        }
        let device = category == "ColorSpace"
            && matches!(
                name.as_bytes(),
                b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" | b"Pattern"
            );
        let held = entries.get(category).and_then(|d| entry(d, &name).cloned());
        let new = match held {
            Some(value) => self.names.enter(category, value),
            None if device => return op.clone(),
            // A name the form's resources lack draws nothing; a fresh name keeps it so.
            None => self.names.fresh(),
        };
        if let Some(slot) = operands.get_mut(at) {
            *slot = Object::Name(new);
        }
        ContentOp::new(Operator::from_keyword(&keyword), operands)
    }

    /// The operators that draw `form` where `Do` did. `clip` keeps its box as a clip.
    fn ops(&mut self, form: &Form, ir: &ContentOps, clip: bool) -> Result<Vec<ContentOp>> {
        let op = |k: &'static [u8], operands: Vec<Object>| ContentOp::new(Operator::from_keyword(k), operands);
        let mut entries: BTreeMap<&'static str, Dict> = BTreeMap::new();
        for category in CATEGORIES {
            if let Some(d) = category_of(self.doc, form.resources.as_ref(), category)? {
                entries.insert(category, d);
            }
        }
        if let Some(spaces) = entries.get("ColorSpace").filter(|_| form.resources.is_some()) {
            // A `Default` space stands in for a device space everywhere in the form, which the
            // page's spaces would do in the copy.
            let defaults = ["DefaultGray", "DefaultRGB", "DefaultCMYK"];
            if spaces
                .iter()
                .any(|(name, _)| defaults.iter().any(|d| name.as_bytes() == d.as_bytes()))
            {
                return Err(self.refuse());
            }
            // A space an inline image names is inside the image's own bytes, which can't be
            // renamed. Any mention of one, wherever it stands in them, counts.
            for image in ir.operators().iter().filter_map(ContentOp::inline_image) {
                if spaces.iter().any(|(name, _)| mentions(image, name)) {
                    return Err(self.refuse());
                }
            }
        }
        let mut out = vec![op(b"q", Vec::new())];
        if form.matrix != Matrix::IDENTITY {
            let m = form.matrix;
            out.push(op(
                b"cm",
                [m.a, m.b, m.c, m.d, m.e, m.f].into_iter().map(Object::number).collect(),
            ));
        }
        if clip {
            let b = form.bbox;
            out.push(op(
                b"re",
                [b.x0, b.y0, b.x1 - b.x0, b.y1 - b.y0]
                    .into_iter()
                    .map(Object::number)
                    .collect(),
            ));
            out.push(op(b"W", Vec::new()));
            out.push(op(b"n", Vec::new()));
        }
        if let Some(oc) = &form.optional {
            let name = self.names.enter("Properties", oc.clone());
            out.push(op(b"BDC", vec![Object::name("OC"), Object::Name(name)]));
        }
        // Balance: what the content closes it must have opened, and only `q` may stay open.
        let (mut saved, mut text, mut marked) = (0usize, false, 0usize);
        for original in ir.operators() {
            match original.operator().keyword() {
                b"q" => saved += 1,
                b"Q" => saved = saved.checked_sub(1).ok_or_else(|| self.refuse())?,
                b"BT" if !text => text = true,
                b"ET" if text => text = false,
                b"BT" | b"ET" => return Err(self.refuse()),
                b"BMC" | b"BDC" => marked += 1,
                b"EMC" => marked = marked.checked_sub(1).ok_or_else(|| self.refuse())?,
                _ => {}
            }
            out.push(self.renamed(original, form, &entries));
        }
        // A text object or marked content left open has no one right place to close it.
        if text || marked > 0 {
            return Err(self.refuse());
        }
        out.extend((0..saved).map(|_| op(b"Q", Vec::new())));
        if form.optional.is_some() {
            out.push(op(b"EMC", Vec::new()));
        }
        out.push(op(b"Q", Vec::new()));
        Ok(out)
    }
}

/// Reads form `object`'s content.
fn form_ir(doc: &laminapdf_model::Document, object: ObjRef, stream: &Stream) -> Result<Option<ContentOps>> {
    let Some(bytes) = tolerant(doc.cos().decode_stream(stream))? else {
        return Ok(None);
    };
    let owner = ContentOwner::Form(LaminaPdfId::object(Kind::Page, object));
    match laminapdf_cos::absent_if_malformed(ContentOps::from_parts(
        owner,
        vec![(Some(object), bytes)],
        doc.cos().limits(),
    )) {
        Ok(ir) => Ok(ir),
        Err(e) if e.must_propagate() => Err(e.into()),
        Err(_) => Ok(None),
    }
}

/// Whether a transparency group can be drawn in the page's content without its group: drawn
/// opaque, and opaque inside (no `XObject`, no pattern, only opaque graphics states), so
/// compositing it on its own first gives what drawing it object by object gives.
fn group_is_opaque(
    doc: &laminapdf_model::Document,
    state: Option<&laminapdf_content::GraphicsState>,
    form: &Form,
    ir: &ContentOps,
) -> Result<bool> {
    let Some(state) = state else { return Ok(false) };
    let opaque = |alpha: f64| (alpha - 1.0).abs() < f64::EPSILON;
    if !opaque(state.fill_alpha)
        || !opaque(state.stroke_alpha)
        || state.blend_mode != BlendMode::Normal
        || state.soft_mask
    {
        return Ok(false);
    }
    let states = category_of(doc, form.resources.as_ref(), "ExtGState")?.unwrap_or_default();
    for op in ir.operators() {
        let operands = op.operands();
        match op.operator().keyword() {
            b"Do" => return Ok(false),
            b"scn" | b"SCN" if matches!(operands.last(), Some(Object::Name(_))) => return Ok(false),
            b"gs" => {
                let value = match operands.first() {
                    Some(Object::Name(n)) => entry(&states, n).cloned(),
                    _ => None,
                };
                // A state the form lacks reads the page's when it has no resources of its own.
                let Some(value) = value else { return Ok(false) };
                if !opaque_state(doc, &value)? {
                    return Ok(false);
                }
            }
            _ => {}
        }
    }
    Ok(true)
}

/// Whether the content the form draws, in page space (`bounds`), lies inside its box drawn
/// through `to_user`: then the box clips nothing and the copy leaves it out, so no number of it
/// (which may have been set by the text the form drew) reaches the page. No bounds keep the box:
/// what was drawn can't be told.
fn inside_box(frame: &PageFrame, bounds: Option<laminapdf_model::RectPt>, form: &Form, to_user: &Matrix) -> bool {
    let Some(bounds) = bounds else { return false };
    // Only an upright box is judged; a turned one keeps its clip.
    if to_user.b.abs() > 1e-9 || to_user.c.abs() > 1e-9 {
        return false;
    }
    let page = frame.rect_to_page(&form.bbox.transformed(to_user));
    let [bx0, by0, bx1, by1] = super::super::relay::rect(&page);
    let [x0, y0, x1, y1] = super::super::relay::rect(&bounds);
    x0 >= bx0 && y0 >= by0 && x1 <= bx1 && y1 <= by1
}

/// Whether `bytes` hold the name `name` as a token: `/` and the name, not followed by a
/// character that would go on with it.
fn mentions(bytes: &[u8], name: &Name) -> bool {
    let mut token = b"/".to_vec();
    token.extend_from_slice(name.as_bytes());
    bytes.windows(token.len()).enumerate().any(|(at, window)| {
        window == token.as_slice()
            && bytes
                .get(at + token.len())
                .is_none_or(|&b| !laminapdf_syntax::is_regular(b))
    })
}

/// Whether the recorded bounds of what `ir` draws (its names read in `resources`) may stop
/// short of what it paints: a shading painted with `sh` fills the clip (and the clip already
/// stops at the box), a form it draws may do so in turn, a Type 3 glyph's procedure draws what
/// it likes past the glyph's box, and stroked or clipping text reaches past its glyphs' boxes.
/// Text shown in a font the content didn't name (the caller's, or a graphics state's) may be a
/// Type 3 font's. A name that can't be read counts as one that may. `state` is the state the
/// form is drawn with.
fn paints_past_bounds(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    state: &laminapdf_content::GraphicsState,
) -> Result<bool> {
    let fonts = category_of(doc, resources, "Font")?;
    let xobjects = category_of(doc, resources, "XObject")?;
    let subtype = |held: Option<&Dict>, op: &ContentOp| -> Result<Option<Vec<u8>>> {
        let value = match (held, op.operands().first()) {
            (Some(held), Some(Object::Name(name))) => entry(held, name).cloned(),
            _ => None,
        };
        let Some(value) = value else { return Ok(None) };
        Ok(tolerant(doc.cos().deref(&value))?
            .as_deref()
            .and_then(|o| match o {
                Object::Dict(d) => Some(d),
                Object::Stream(s) => Some(&s.dict),
                _ => None,
            })
            .and_then(|d| d.get_name("Subtype").map(<[u8]>::to_vec)))
    };
    let states = category_of(doc, resources, "ExtGState")?;
    let (mut named_font, mut mode, mut saved) = (false, state.text.render_mode, Vec::new());
    for op in ir.operators() {
        let past = match op.operator().keyword() {
            b"sh" => true,
            b"Do" => subtype(xobjects.as_ref(), op)?.is_none_or(|s| s != b"Image"),
            b"Tf" => {
                named_font = true;
                subtype(fonts.as_ref(), op)?.is_none_or(|s| s == b"Type3")
            }
            // A graphics state that sets a font: that font may be a Type 3 one.
            b"gs" => {
                let held = match (states.as_ref(), op.operands().first()) {
                    (Some(states), Some(Object::Name(name))) => entry(states, name).cloned(),
                    _ => None,
                };
                let dict = match held {
                    Some(h) => tolerant(doc.cos().deref(&h))?.and_then(|o| o.as_dict().cloned()),
                    None => None,
                };
                dict.is_none_or(|d| d.get("Font").is_some())
            }
            b"q" => {
                saved.push(mode);
                false
            }
            b"Q" => {
                mode = saved.pop().unwrap_or(mode);
                false
            }
            b"Tr" => {
                mode = op.operands().first().and_then(Object::as_int).unwrap_or(mode);
                false
            }
            b"Tj" | b"TJ" | b"'" | b"\"" => !named_font || !matches!(mode, 0 | 3),
            _ => false,
        };
        if past {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `ir` paints with a pattern (`scn`, `SCN`, or the lenient `sc` and `SC`, with a name).
fn paints_with_a_pattern(ir: &ContentOps) -> bool {
    ir.operators().iter().any(|op| {
        matches!(op.operator().keyword(), b"scn" | b"SCN" | b"sc" | b"SC")
            && matches!(op.operands().last(), Some(Object::Name(_)))
    })
}

/// Copies each form of `reached` into page `index`'s content in place of its `Do`, drops the
/// PostScript `XObject`s, and writes the page with the new names in its own resources.
pub(super) fn copy(
    doc: &mut laminapdf_model::Document,
    index: usize,
    mut ir: ContentOps,
    reached: &Reached,
    work: &Work,
) -> Result<Copied> {
    let refuse = || cant_copy(index);
    let (cos_page, frame, resources) = {
        let pages = doc.pages()?;
        let page = pages.get(index).ok_or(Error::RedactionIncomplete {
            page: index,
            reason: "it is gone",
        })?;
        (page.cos().clone(), page.frame()?, page.resources().cloned())
    };
    let mut copied = Copied::default();
    let mut names = Names::new(doc, resources.as_ref(), &ir)?;
    let mut replaced = Vec::new();
    // The forms walked so far, none of which draws itself, and the budget for those walks.
    let mut checked = BTreeSet::new();
    let budget = Budget::new();
    for &object_index in &reached.forms {
        let Some(object) = ir.objects().get(object_index) else {
            continue;
        };
        let at = object.operators().start;
        // A form object is its `Do` alone; one inside a text object is part of that object, so
        // it is never reached here (the page's own check refuses it).
        if object.operators().len() != 1 {
            return Err(refuse());
        }
        let name = ir.operators().get(at).and_then(do_name).ok_or_else(refuse)?;
        let (object_ref, stream) = xobject(doc, resources.as_ref(), name)?.ok_or_else(refuse)?;
        if stream.dict.get_name("Subtype") != Some(b"Form".as_slice()) {
            return Err(refuse());
        }
        let form = form(doc, object_ref, &stream, index)?;
        if checked.insert(object_ref.num)
            && super::graph::draws_itself(doc, object_ref, &stream.dict, resources.as_ref(), &budget)?
        {
            return Err(refuse());
        }
        let content = form_ir(doc, object_ref, &stream)?.ok_or_else(refuse)?;
        work.spend(content.operators().len())?;
        let lends = match &form.resources {
            Some(r) => crate::content::borrows_resources(doc, r) || super::pruning::lends_to_groups(doc, r)?,
            None => false,
        };
        let structure = content.marked().iter().any(|m| m.mcid.is_some());
        if lends || structure || (form.group && !group_is_opaque(doc, object.state(), &form, &content)?) {
            return Err(refuse());
        }
        let state = object.state().ok_or_else(refuse)?;
        let to_user = form.matrix.then(&state.ctm);
        // A pattern's space is the default space of the stream that paints with it (ISO 32000-2
        // §8.7.2): copied into the page, it would be the page's.
        let inherited = state.fill.pattern.is_some() || state.stroke.pattern.is_some();
        if to_user != Matrix::IDENTITY && (inherited || paints_with_a_pattern(&content)) {
            return Err(refuse());
        }
        let read_in = form.resources.as_ref().or(resources.as_ref());
        let clip =
            paints_past_bounds(doc, &content, read_in, state)? || !inside_box(&frame, object.bounds(), &form, &to_user);
        if clip {
            let corners = [
                (form.bbox.x0, form.bbox.y0),
                (form.bbox.x1, form.bbox.y0),
                (form.bbox.x1, form.bbox.y1),
                (form.bbox.x0, form.bbox.y1),
            ]
            .map(|(x, y)| {
                let (u, v) = to_user.apply(x, y);
                [u, v]
            });
            // Each edge on its own: an edge after a removed stretch was set where its text ended.
            for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                copied.clips.push([*a, *b, *b, *a]);
            }
        }
        let ops = Writing {
            doc,
            index,
            names: &mut names,
        }
        .ops(&form, &content, clip)?;
        replaced.push((object.id(), ops));
        copied.originals.insert(form.object.num);
    }
    for (id, ops) in replaced {
        // Each splice moves the operators after it, so it costs the page's length.
        work.spend(ir.operators().len() + ops.len())?;
        if !ir.replace(id, ops) {
            return Err(refuse());
        }
    }
    let dropped: Vec<_> = reached
        .postscript
        .iter()
        .filter_map(|&i| ir.objects().get(i).map(laminapdf_content::ContentObject::id))
        .collect();
    for id in dropped {
        ir.remove(id);
    }
    let added: Vec<(laminapdf_content::ResourceName, Object)> = names
        .added
        .into_iter()
        .map(|((category, name), value)| (laminapdf_content::ResourceName::new(category, name), value))
        .collect();
    let mut writer = PageContentWriter::new(doc.cos_mut().edit(), &cos_page)?;
    writer.write_parts(&ir, &ir.encode())?;
    writer.set_resources(added)?;
    Ok(copied)
}

/// Copies into page `index` each form its marks reach and drops its PostScript `XObject`s
/// ([`copy`]), round after round until none is left (a copy may hold another form a mark
/// reaches), at most as deep as the reader follows forms. Returns the forms copied and the
/// clips the copies kept.
pub(super) fn copy_reached(
    doc: &mut laminapdf_model::Document,
    index: usize,
    marks: &[Redact],
    language: Option<&str>,
    work: &Work,
    streams: &mut BTreeSet<u32>,
) -> Result<Copied> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let areas: Vec<RedactArea> = marks.iter().map(|m| m.area.clone()).collect();
    let mut all = Copied::default();
    let mut taken = 0usize;
    let depth = doc.cos().limits().max_xobject_depth();
    for round in 0..=depth {
        let (reached, ir) = {
            let pages = doc.pages()?;
            let page = pages.get(index).ok_or(incomplete("it is gone"))?;
            let read = read(doc, &page, index)?;
            work.spend(read.text.glyphs.len())?;
            let selection = read.selector.select(&areas, language);
            if selection.warnings.contains(&SelectionWarning::UnreadableText) {
                return Err(incomplete("it shows text that can't be read or placed"));
            }
            let quads = mark_quads(&read.selector, marks);
            let taken: BTreeSet<usize> = selection.glyphs.iter().map(|g| g.index).collect();
            (reached(doc, page.resources(), &read, &quads, &taken, work)?, read.ir)
        };
        if reached.is_empty() {
            return Ok(all);
        }
        if round == depth {
            return Err(incomplete("its forms nest deeper than the reader follows"));
        }
        taken += reached.forms.len();
        if taken > MAX_COPIES {
            return Err(incomplete(
                "its marks reach more drawings of forms than applying copies",
            ));
        }
        let copied = copy(doc, index, ir, &reached, work)?;
        all.originals.extend(copied.originals);
        all.clips.extend(copied.clips);
        streams.extend(super::pruning::contents_of(doc, index)?);
    }
    Ok(all)
}
