//! The draw graph and pruning (E12 plan §3.3): once every marked page is edited, what the
//! document actually draws decides which originals stay. An original is an object applying
//! replaced: a content stream a page drew before, a form copied into a page, the appearance of
//! a mark that went. Each one nothing draws any more leaves every dictionary and array that
//! names it, and the object itself goes; then no original nothing draws may be reachable from
//! the trailer, or applying fails (`redaction-incomplete`).
//!
//! What is drawn starts from every page's content and from the appearances (and widget icons)
//! of every annotation someone can see and no applied mark meets (one that may or may not be
//! shown refuses the apply when it draws an original), and follows
//! every `Do`, Type 3 glyph procedure, tiling pattern, shading and soft-mask group they name,
//! each name read
//! against the resources it is drawn with (a form or glyph procedure without its own reads its
//! caller's, §7.8.3). Content that can't be read counts as drawing everything its resources
//! hold, so what it may draw stays. The walk shares the sanitiser's work budget: running
//! out fails the op.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use laminapdf_content::{ContentOps, ContentOwner};
use laminapdf_cos::{Dict, Name, ObjRef, Object, tolerant};
use laminapdf_model::{Kind, LaminaPdfId};

use super::copies::entry;
use crate::error::{Error, Result};
use crate::sanitise::walk::{self, Budget};

/// Whose resources a content stream's names read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// The page, form, pattern or font object with these resources.
    Object(u32),
    /// A page or font that is a direct dictionary, numbered as the walk met it.
    Direct(u32),
    /// No resources (an appearance stream without its own).
    None,
}

/// The walk over what the document draws.
struct Graph<'d> {
    doc: &'d laminapdf_model::Document,
    budget: &'d Budget,
    /// Every object drawn: content streams, forms, images, fonts, patterns, shadings.
    drawn: BTreeSet<u32>,
    /// Each content stream with the resources it was read against.
    seen: BTreeSet<(u32, Owner)>,
    pending: Vec<(u32, Owner)>,
    resources: BTreeMap<Owner, Rc<Dict>>,
    next_direct: u32,
}

impl<'d> Graph<'d> {
    fn new(doc: &'d laminapdf_model::Document, budget: &'d Budget) -> Self {
        Self {
            doc,
            budget,
            drawn: BTreeSet::new(),
            seen: BTreeSet::new(),
            pending: Vec::new(),
            resources: BTreeMap::new(),
            next_direct: 0,
        }
    }

    fn deref(&self, value: &Object) -> Result<Option<Object>> {
        Ok(tolerant(self.doc.cos().deref(value))?.map(|o| (*o).clone()))
    }

    /// The dictionary `value` is or names (a stream's dictionary for a stream).
    fn dict(&self, value: &Object) -> Result<Option<Dict>> {
        Ok(self.deref(value)?.and_then(|o| walk::dict_of(&o).cloned()))
    }

    /// Notes `value` drawn when it is a reference.
    fn mark(&mut self, value: &Object) {
        if let Some(num) = walk::number(value) {
            self.drawn.insert(num);
        }
    }

    /// The owner whose resources a stream with dictionary `dict` reads: itself when it has
    /// resources of its own, else `caller`.
    fn owner_of(&mut self, own: Owner, dict: &Dict, caller: Owner) -> Result<Owner> {
        match dict.get("Resources") {
            Some(value) => {
                let resources = self.dict(value)?.unwrap_or_default();
                self.budget.spend(resources.len())?;
                self.resources.insert(own, Rc::new(resources));
                Ok(own)
            }
            None => Ok(caller),
        }
    }

    /// Queues the content stream `value` names, read against its own resources or `caller`'s.
    fn visit(&mut self, value: &Object, caller: Owner) -> Result<()> {
        self.budget.charge()?;
        self.mark(value);
        let Some(num) = walk::number(value) else { return Ok(()) };
        let Some(Object::Stream(stream)) = self.deref(value)? else {
            return Ok(());
        };
        let owner = self.owner_of(Owner::Object(num), &stream.dict, caller)?;
        if self.seen.insert((num, owner)) {
            self.pending.push((num, owner));
        }
        Ok(())
    }

    /// What drawing `XObject` `value` draws.
    fn xobject(&mut self, value: &Object, caller: Owner) -> Result<()> {
        self.mark(value);
        let is_form = self
            .dict(value)?
            .is_some_and(|d| d.get_name("Subtype") == Some(b"Form".as_slice()));
        if is_form { self.visit(value, caller) } else { Ok(()) }
    }

    /// What showing text in font `value` draws: a Type 3 font's glyph procedures.
    fn font(&mut self, value: &Object, caller: Owner) -> Result<()> {
        self.mark(value);
        let Some(font) = self.dict(value)? else { return Ok(()) };
        if font.get_name("Subtype") != Some(b"Type3".as_slice()) {
            return Ok(());
        }
        let own = if let Some(num) = walk::number(value) {
            Owner::Object(num)
        } else {
            self.next_direct += 1;
            Owner::Direct(self.next_direct)
        };
        let owner = self.owner_of(own, &font, caller)?;
        let Some(procs) = font.get("CharProcs").map(|p| self.dict(p)).transpose()?.flatten() else {
            return Ok(());
        };
        for (_, procedure) in procs.iter() {
            self.budget.charge()?;
            self.mark(procedure);
            let Some(num) = walk::number(procedure) else { continue };
            if self.seen.insert((num, owner)) {
                self.pending.push((num, owner));
            }
        }
        Ok(())
    }

    /// What painting with pattern `value` draws: a tiling pattern's cell, a shading pattern's
    /// shading.
    fn pattern(&mut self, value: &Object, caller: Owner) -> Result<()> {
        self.mark(value);
        match self.deref(value)? {
            Some(Object::Stream(_)) => self.visit(value, caller),
            Some(Object::Dict(d)) => {
                if let Some(shading) = d.get("Shading") {
                    self.mark(shading);
                }
                // Its graphics state, with any soft mask's group (ISO 32000-2 §8.7.4.1).
                match d.get("ExtGState") {
                    Some(state) => self.state(state, caller),
                    None => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    /// What graphics state `value` draws: its soft mask's group, its font.
    fn state(&mut self, value: &Object, caller: Owner) -> Result<()> {
        self.mark(value);
        let Some(state) = self.dict(value)? else { return Ok(()) };
        if let Some(mask) = state.get("SMask") {
            self.mark(mask);
            if let Some(group) = self.dict(mask)?.and_then(|m| m.get("G").cloned()) {
                self.visit(&group, caller)?;
            }
        }
        if let Some(Object::Array(font)) = state.get("Font").map(|f| self.deref(f)).transpose()?.flatten()
            && let Some(font) = font.first()
        {
            self.font(font, caller)?;
        }
        Ok(())
    }

    /// The resource `name` of `category` in `owner`'s resources.
    fn named(&self, owner: Owner, category: &str, name: &Name) -> Result<Option<Object>> {
        let Some(resources) = self.resources.get(&owner) else {
            return Ok(None);
        };
        let Some(entries) = resources.get(category).map(|c| self.dict(c)).transpose()?.flatten() else {
            return Ok(None);
        };
        Ok(entry(&entries, name).cloned())
    }

    /// What `owner`'s resources may draw, every entry of them: for content that can't be read.
    fn everything(&mut self, owner: Owner) -> Result<()> {
        let Some(resources) = self.resources.get(&owner).cloned() else {
            return Ok(());
        };
        for category in ["XObject", "Font", "Pattern", "Shading", "ExtGState"] {
            let Some(entries) = resources.get(category).map(|c| self.dict(c)).transpose()?.flatten() else {
                continue;
            };
            for (_, value) in entries.iter() {
                self.budget.charge()?;
                match category {
                    "XObject" => self.xobject(value, owner)?,
                    "Font" => self.font(value, owner)?,
                    "Pattern" => self.pattern(value, owner)?,
                    "ExtGState" => self.state(value, owner)?,
                    _ => self.mark(value),
                }
            }
        }
        Ok(())
    }

    /// What the operators of `ir`, read against `owner`'s resources, draw.
    fn content(&mut self, ir: &ContentOps, owner: Owner) -> Result<()> {
        self.budget.spend(ir.operators().len())?;
        for op in ir.operators() {
            let operands = op.operands();
            let (category, at) = match op.operator().keyword() {
                b"Do" => ("XObject", operands.first()),
                b"Tf" => ("Font", operands.first()),
                b"scn" | b"SCN" => ("Pattern", operands.last()),
                b"sh" => ("Shading", operands.first()),
                b"gs" => ("ExtGState", operands.first()),
                _ => continue,
            };
            let Some(Object::Name(name)) = at else { continue };
            let Some(value) = self.named(owner, category, name)? else {
                continue;
            };
            match category {
                "XObject" => self.xobject(&value, owner)?,
                "Font" => self.font(&value, owner)?,
                "Pattern" => self.pattern(&value, owner)?,
                "ExtGState" => self.state(&value, owner)?,
                _ => self.mark(&value),
            }
        }
        Ok(())
    }

    /// Reads every queued content stream.
    fn drain(&mut self) -> Result<()> {
        while let Some((num, owner)) = self.pending.pop() {
            self.budget.charge()?;
            let object = walk::object_ref(self.doc, num);
            let read = match tolerant(self.doc.object(num))?.as_deref() {
                Some(Object::Stream(stream)) => match tolerant(self.doc.cos().decode_stream(stream))? {
                    Some(bytes) => laminapdf_cos::absent_if_malformed(ContentOps::from_parts(
                        ContentOwner::Form(LaminaPdfId::object(Kind::Page, object)),
                        vec![(Some(object), bytes)],
                        self.doc.cos().limits(),
                    )),
                    None => Ok(None),
                },
                _ => Ok(None),
            };
            match read {
                Ok(Some(ir)) => self.content(&ir, owner)?,
                Err(e) if e.must_propagate() => return Err(e.into()),
                _ => self.everything(owner)?,
            }
        }
        Ok(())
    }

    /// Every page's content, with its resources.
    fn pages(&mut self) -> Result<()> {
        let doc = self.doc;
        for page in doc.pages()?.iter() {
            self.budget.charge()?;
            let owner = if let Some(object) = page.cos().obj_ref {
                Owner::Object(object.num)
            } else {
                self.next_direct += 1;
                Owner::Direct(self.next_direct)
            };
            self.resources
                .insert(owner, Rc::new(page.resources().cloned().unwrap_or_default()));
            if let Some(contents) = page.cos().dict.get("Contents") {
                self.mark(contents);
                if let Some(Object::Array(items)) = self.deref(contents)? {
                    for item in &items {
                        self.mark(item);
                    }
                }
            }
            match ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) {
                Ok(ir) => self.content(&ir, owner)?,
                Err(e) if e.must_propagate() => return Err(e.into()),
                Err(_) => self.everything(owner)?,
            }
        }
        Ok(())
    }

    /// Every appearance stream and widget icon of the annotations `kept` says still count.
    fn appearances(&mut self, sight: &dyn Fn(usize, &Dict) -> Result<Sight>, want: Sight) -> Result<()> {
        let doc = self.doc;
        for (index, (_, links)) in crate::annot::every_annotation(doc)?.iter().enumerate() {
            for link in links {
                self.budget.charge()?;
                let Some(object) = link.id.as_lamina_id().obj_ref() else {
                    continue;
                };
                let Some(annotation) = crate::annot::object_dict(doc, object)? else {
                    continue;
                };
                if sight(index, &annotation)? != want {
                    continue;
                }
                let mut streams = Vec::new();
                for (key, names) in [("AP", ["N", "R", "D"]), ("MK", ["I", "RI", "IX"])] {
                    let Some(value) = annotation.get(key) else { continue };
                    // The dictionaries on the way count as drawn too: another annotation may
                    // share them with one that went.
                    self.mark(value);
                    let Some(holder) = self.dict(value)? else { continue };
                    for name in names {
                        let Some(value) = holder.get(name) else { continue };
                        self.mark(value);
                        match self.deref(value)? {
                            // One stream, or one for each appearance state.
                            Some(Object::Dict(states)) => streams.extend(states.iter().map(|(_, s)| s.clone())),
                            Some(_) => streams.push(value.clone()),
                            None => {}
                        }
                    }
                }
                for stream in streams {
                    self.visit(&stream, Owner::None)?;
                }
            }
        }
        Ok(())
    }
}

/// Whether an annotation is drawn, as the draw graph judges it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sight {
    /// Shown or printed where no applied mark is: what its appearance draws stays.
    Seen,
    /// Shown nowhere (hidden, an empty rectangle, off its page), or meeting an applied mark:
    /// what its appearance draws counts for nothing.
    Unseen,
    /// Shown or not depending on the reader or the person (a layer they can turn on, a
    /// rectangle off the page that doesn't zoom or turn with it, not viewed and not printed):
    /// an original it draws refuses the apply, since keeping or deleting it would both guess.
    Unsure,
}

/// Where applying's marks and the pages' crop boxes are, for judging which annotations draw.
struct Seen<'a> {
    /// Each marked page's applied marks, as boxes in user space.
    marks: &'a BTreeMap<usize, Vec<[f64; 4]>>,
    /// Each page's crop box in user space, by position; `None` when it can't be read.
    crops: Vec<Option<[f64; 4]>>,
}

/// How the annotation `annotation` on page `index` is drawn ([`Sight`]). Hidden (`/F` bit 2,
/// ISO 32000-2 §12.5.3), an empty rectangle, or one off the page's crop box that zooms and turns
/// with the page is unseen; so is one an applied mark meets. Not viewed (bit 6) but printed (bit
/// 3) is seen. Not viewed and not printed, in an optional content group off as the file opens,
/// or off the crop box with `NoZoom` or `NoRotate` (bits 4 and 5, drawn where the reader puts
/// it) is unsure.
fn sight_of(doc: &laminapdf_model::Document, seen: &Seen<'_>, index: usize, annotation: &Dict) -> Result<Sight> {
    let flags = match annotation.get("F") {
        Some(f) => tolerant(doc.cos().deref(f))?.and_then(|o| o.as_int()).unwrap_or(0),
        None => 0,
    };
    let (hidden, print, no_zoom, no_rotate, no_view) = (2, 4, 8, 16, 32);
    if flags & hidden != 0 {
        return Ok(Sight::Unseen);
    }
    // An annotation without a readable rectangle can't be placed, so it is taken as seen.
    let rect = match annotation.get("Rect") {
        Some(rect) => tolerant(doc.cos().deref(rect))?.map(|o| (*o).clone()),
        None => None,
    };
    let values: Vec<f64> = match &rect {
        Some(Object::Array(items)) => items.iter().filter_map(Object::as_f64).collect(),
        _ => Vec::new(),
    };
    if let [ax0, ay0, ax1, ay1] = values.as_slice() {
        let (ax0, ax1) = (ax0.min(*ax1), ax0.max(*ax1));
        let (ay0, ay1) = (ay0.min(*ay1), ay0.max(*ay1));
        let meets = |[x0, y0, x1, y1]: &[f64; 4]| ax0 < *x1 && *x0 < ax1 && ay0 < *y1 && *y0 < ay1;
        if ax1 <= ax0 || ay1 <= ay0 {
            return Ok(Sight::Unseen);
        }
        if seen.crops.get(index).copied().flatten().is_some_and(|c| !meets(&c)) {
            return Ok(if flags & (no_zoom | no_rotate) == 0 {
                Sight::Unseen
            } else {
                Sight::Unsure
            });
        }
        if seen.marks.get(&index).is_some_and(|boxes| boxes.iter().any(meets)) {
            return Ok(Sight::Unseen);
        }
    }
    if flags & no_view != 0 && flags & print == 0 {
        return Ok(Sight::Unsure);
    }
    if let Some(oc) = annotation.get("OC")
        && doc.optional_content_off(oc)?
    {
        return Ok(Sight::Unsure);
    }
    Ok(Sight::Seen)
}

/// The annotations whose appearance dictionary has a normal appearance (`/N`) now, by object.
fn with_normal_appearance(doc: &laminapdf_model::Document, budget: &Budget) -> Result<Vec<ObjRef>> {
    let mut out = Vec::new();
    for (_, links) in crate::annot::every_annotation(doc)? {
        for link in links {
            budget.charge()?;
            let Some(object) = link.id.as_lamina_id().obj_ref() else {
                continue;
            };
            if normal_appearance(doc, object)? {
                out.push(object);
            }
        }
    }
    Ok(out)
}

/// Whether annotation `object` has an appearance dictionary with a normal appearance that is a
/// stream or a states dictionary with at least one state.
fn normal_appearance(doc: &laminapdf_model::Document, object: ObjRef) -> Result<bool> {
    let Some(annotation) = crate::annot::object_dict(doc, object)? else {
        return Ok(false);
    };
    let Some(ap) = annotation.get("AP") else {
        return Ok(false);
    };
    let Some(ap) = tolerant(doc.cos().deref(ap))?.and_then(|o| o.as_dict().cloned()) else {
        return Ok(false);
    };
    let Some(normal) = ap.get("N") else { return Ok(false) };
    Ok(match tolerant(doc.cos().deref(normal))?.as_deref() {
        Some(Object::Stream(_)) => true,
        Some(Object::Dict(states)) => !states.is_empty(),
        _ => false,
    })
}

/// Takes every reference to one of `gone` out of `value`: a dictionary loses the entry, an
/// array holds `null` in its place. Whether anything changed.
fn strip(value: &mut Object, gone: &BTreeSet<u32>, depth: usize, budget: &Budget) -> Result<bool> {
    let named = |v: &Object| walk::number(v).is_some_and(|n| gone.contains(&n));
    let nested = |v: &Object| matches!(v, Object::Array(_) | Object::Dict(_) | Object::Stream(_));
    if depth > walk::MAX_DEPTH {
        return Err(Error::SanitiseLimit);
    }
    let mut changed = false;
    match value {
        Object::Array(items) => {
            budget.charge()?;
            for item in items.iter_mut() {
                if named(item) {
                    *item = Object::Null;
                    changed = true;
                } else if nested(item) {
                    changed |= strip(item, gone, depth + 1, budget)?;
                }
            }
        }
        Object::Dict(_) | Object::Stream(_) => {
            budget.charge()?;
            let dict = match value {
                Object::Dict(d) => d,
                Object::Stream(s) => &mut s.dict,
                _ => return Ok(false),
            };
            if dict.iter().any(|(_, v)| named(v)) {
                *dict = dict
                    .iter()
                    .filter(|(_, v)| !named(v))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                changed = true;
            }
            for (_, item) in dict.iter_mut() {
                if nested(item) {
                    changed |= strip(item, gone, depth + 1, budget)?;
                }
            }
        }
        _ => {}
    }
    Ok(changed)
}

/// Whether drawing form `form` (with dictionary `dict`, its names read in `caller`'s resources
/// when it has none) draws it again, itself or through anything it draws.
pub(super) fn draws_itself(
    doc: &laminapdf_model::Document,
    form: ObjRef,
    dict: &Dict,
    caller: Option<&Dict>,
    budget: &Budget,
) -> Result<bool> {
    let mut graph = Graph::new(doc, budget);
    let page = Owner::Direct(0);
    graph
        .resources
        .insert(page, Rc::new(caller.cloned().unwrap_or_default()));
    let owner = graph
        .owner_of(Owner::Object(form.num), dict, page)
        .map_err(past_budget)?;
    // Queued without being marked drawn: only a drawing from inside marks it.
    graph.seen.insert((form.num, owner));
    graph.pending.push((form.num, owner));
    graph.drain().map_err(past_budget)?;
    Ok(graph.drawn.contains(&form.num))
}

/// The walk shares the sanitiser's budget; past it, applying fails as any limit does.
fn past_budget(error: Error) -> Error {
    match error {
        Error::SanitiseLimit => Error::Cos(laminapdf_cos::Error::LimitExceeded {
            limit: laminapdf_cos::Limit::ContentOperators,
            at: None,
        }),
        other => other,
    }
}

/// Settles the originals after an apply (see the module's comment): `originals` are the objects
/// applying replaced, `marks` each marked page's applied marks as boxes in user space, and
/// `page` the page a refusal names.
pub(super) fn settle(
    doc: &mut laminapdf_model::Document,
    originals: &BTreeSet<u32>,
    marks: &BTreeMap<usize, Vec<[f64; 4]>>,
    page: usize,
) -> Result<()> {
    let budget = Budget::new();
    settle_within(doc, originals, marks, page, &budget).map_err(past_budget)
}

fn settle_within(
    doc: &mut laminapdf_model::Document,
    originals: &BTreeSet<u32>,
    marks: &BTreeMap<usize, Vec<[f64; 4]>>,
    page: usize,
    budget: &Budget,
) -> Result<()> {
    if originals.is_empty() {
        return Ok(());
    }
    let mut crops = Vec::new();
    for page in doc.pages()?.iter() {
        budget.charge()?;
        crops.push(page.crop_box()?.map(|c| [c.x0, c.y0, c.x1, c.y1]));
    }
    let seen = Seen { marks, crops };
    let sight = |index, annotation: &Dict| sight_of(doc, &seen, index, annotation);
    let drawn = {
        let mut graph = Graph::new(doc, budget);
        graph.pages()?;
        graph.appearances(&sight, Sight::Seen)?;
        graph.drain()?;
        graph.drawn
    };
    let gone: BTreeSet<u32> = originals.difference(&drawn).copied().collect();
    if gone.is_empty() {
        return Ok(());
    }
    let maybe = {
        let mut graph = Graph::new(doc, budget);
        graph.appearances(&sight, Sight::Unsure)?;
        graph.drain()?;
        graph.drawn
    };
    if maybe.iter().any(|n| gone.contains(n)) {
        return Err(Error::RedactionIncomplete {
            page,
            reason: "an annotation that may be shown draws something it replaced",
        });
    }
    let shown = with_normal_appearance(doc, budget)?;
    for (num, object) in walk::every_object(doc, budget)? {
        if gone.contains(&num) {
            continue;
        }
        let mut edited = (*object).clone();
        if strip(&mut edited, &gone, 0, budget)? {
            let r = walk::object_ref(doc, num);
            doc.cos_mut().edit().set(r, edited)?;
        }
    }
    for &num in &gone {
        walk::delete(doc, num)?;
    }
    // An appearance dictionary left without its normal appearance is invalid (§12.5.5): the
    // annotation loses it whole and is drawn as having none.
    for object in shown {
        if !normal_appearance(doc, object)? {
            crate::pages::edit_dict(doc, object, |d| {
                d.remove("AP");
            })?;
        }
    }
    // The check: nothing applying replaced and nothing draws is reachable any more.
    if walk::reachable(doc, budget, None)?.iter().any(|n| gone.contains(n)) {
        return Err(Error::RedactionIncomplete {
            page,
            reason: "an object it replaced is still reachable",
        });
    }
    Ok(())
}
