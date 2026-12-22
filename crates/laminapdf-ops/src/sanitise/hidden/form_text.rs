//! Low-contrast, tiny and covered text inside Form `XObject`s (#927). A form is one stream
//! that everything drawing it shares, and whether its text shows depends on where it is drawn,
//! so a glyph goes only when every place that draws the form hides it.
//!
//! Every page is read once more, and each drawing of a form is judged by the same flags as the
//! page's own text. A glyph goes only when
//! - every drawing of its form flags it low contrast, tiny or covered;
//! - nothing but the pages can draw the form: no annotation appearance, tiling pattern, Type 3
//!   glyph procedure, soft mask, template page or other entry that names it ([`elsewhere`]);
//! - every page can be read to the end, so no drawing goes unseen; and
//! - the form's bytes written for one drawing's text state (the size and spacing it inherits,
//!   which size the gap a glyph leaves) are the ones written for every other's.
//!
//! Anything else stays, and the page's plan lists it as `hidden-text-in-form`.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectId, ContentObjectKind, ContentOps, GraphicsState, Op, Visitor};
use laminapdf_cos::{Dict, ObjRef, Object, tolerant};
use laminapdf_extract::{ExtractError, HiddenGlyphs};
use laminapdf_model::Visibility;
use laminapdf_syntax::CancelToken;

use super::super::report::{KeptKind, RemovedKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::alternates::{self, Aftermath};
use super::page;
use super::streams::{self, Role, Shared};
use super::{Place, Plan, delete};
use crate::error::Result;

/// How many text states a text object may be drawn in and still be edited: each is written out
/// and compared.
const STATES: usize = 64;

/// What sizes the gap a removed glyph leaves, and whether the text clips: the rendering mode,
/// and the bits of the font size, character spacing, word spacing and horizontal scaling.
type State = (i64, [u64; 4]);

/// One graphics state for each text state a form's text object begins in, by the form's number
/// and the offset of the object's `BT`.
type States = BTreeMap<(u32, usize), BTreeMap<State, GraphicsState>>;

fn state_key(state: &GraphicsState) -> State {
    let text = &state.text;
    (
        text.render_mode,
        [
            text.font_size,
            text.char_spacing,
            text.word_spacing,
            text.horizontal_scaling,
        ]
        .map(f64::to_bits),
    )
}

/// One drawing of a form, as a page's walk saw it.
struct Drawing {
    form: u32,
    /// Where each of its text objects begins (the offset of the `BT` in the form's content),
    /// and the text state before it.
    starts: Vec<(usize, State)>,
    /// Its own text shows: each one's number among the page's shows, and its operator's offset.
    shows: Vec<(u32, usize)>,
    /// The offset of the operator it is running.
    at: usize,
    /// It, or a form that draws it, is composited under a blend mode or a soft mask.
    blended: bool,
}

/// Follows a page's walk into every form.
#[derive(Default)]
struct Spy {
    /// The drawings being run, innermost last.
    open: Vec<usize>,
    drawings: Vec<Drawing>,
    /// The page's text shows so far, numbered as the extracted glyphs number them.
    shows: u32,
    /// The operators run, for the budget.
    operators: usize,
    /// The states seen, at most [`STATES`] for each text object.
    states: States,
}

impl Spy {
    fn current(&mut self) -> Option<&mut Drawing> {
        let &index = self.open.last()?;
        self.drawings.get_mut(index)
    }
}

impl Visitor for Spy {
    fn operator(&mut self, op: &Op<'_>, depth: usize) {
        self.operators = self.operators.saturating_add(1);
        if depth > 0
            && let Some(drawing) = self.current()
        {
            drawing.at = op.offset;
        }
    }

    fn operator_state(&mut self, op: &Op<'_>, state: &GraphicsState, depth: usize) {
        if depth == 0 || op.operator.keyword() != b"BT" {
            return;
        }
        let key = state_key(state);
        let Some(drawing) = self.current() else { return };
        drawing.starts.push((op.offset, key));
        let form = drawing.form;
        let known = self.states.entry((form, op.offset)).or_default();
        if known.len() < STATES {
            known.entry(key).or_insert_with(|| state.clone());
        }
    }

    fn shown_text(&mut self, show: &laminapdf_content::TextShow<'_>, _: laminapdf_content::TextAdvance) {
        let number = self.shows;
        self.shows = self.shows.saturating_add(1);
        if show.depth > 0
            && let Some(drawing) = self.current()
        {
            drawing.shows.push((number, drawing.at));
        }
    }

    fn enter_xobject(&mut self, form: &laminapdf_content::FormXObject<'_>) {
        // A group may set its own blend mode back to `Normal`; what composites it stays.
        let blended = form.state.blend_mode != laminapdf_model::BlendMode::Normal
            || form.state.soft_mask
            || self.current().is_some_and(|outer| outer.blended);
        self.open.push(self.drawings.len());
        self.drawings.push(Drawing {
            // No form is object 0, so a drawing without an object matches none.
            form: form.object.map_or(0, |r| r.num),
            starts: Vec::new(),
            shows: Vec::new(),
            at: 0,
            blended,
        });
    }

    fn leave_xobject(&mut self, _: &laminapdf_content::FormXObject<'_>) {
        self.open.pop();
    }
}

/// One text object of a form, over every drawing seen.
struct Text {
    /// Each glyph's operator in the form.
    operators: Vec<usize>,
    /// Each glyph as it was read.
    glyphs: Vec<page::Read>,
    /// Whether every drawing hides each glyph.
    everywhere: Vec<bool>,
    /// Why drawings hide each glyph, of the reasons that count: empty for one that none hides so.
    why: Vec<BTreeSet<&'static str>>,
    /// Some drawing hides some glyph of it.
    hidden: bool,
    /// The text states it begins in.
    states: BTreeSet<State>,
    /// Drawings differ in more than what they hide, so its glyphs can't be told apart.
    stuck: bool,
}

/// A form with text objects, over every drawing seen.
struct Form {
    ir: ContentOps,
    /// For each operator, the object that holds it.
    owners: Vec<Option<usize>>,
    /// Its text objects that show something, by ID.
    texts: BTreeMap<ContentObjectId, Option<Text>>,
    /// Some drawing hides some glyph of it.
    candidate: bool,
    /// It hides a glyph outside every text object, which stays.
    stray: bool,
}

/// Takes one drawing of `form` into account, with the page's text as `hidden` judged it and
/// each show's glyphs (`shows`).
fn digest(form: &mut Form, drawing: &Drawing, hidden: &HiddenGlyphs, shows: &BTreeMap<u32, std::ops::Range<usize>>) {
    let object_at = |offset: usize| -> Option<(usize, ContentObjectId)> {
        let operator = form.ir.operator_at(offset)?;
        let object = form
            .owners
            .get(operator)
            .copied()
            .flatten()
            .and_then(|o| form.ir.objects().get(o))?;
        Some((operator, object.id()))
    };
    let mut seen: BTreeMap<ContentObjectId, Vec<(usize, usize)>> = BTreeMap::new();
    let mut stray = false;
    let mut candidate = false;
    for &(number, offset) in &drawing.shows {
        let glyphs = shows.get(&number).cloned().unwrap_or_default();
        let flagged = glyphs
            .clone()
            .any(|g| page::text_reason(hidden.reasons.get(g).copied().flatten()).is_some());
        candidate |= flagged;
        match object_at(offset) {
            Some((operator, id)) if form.texts.contains_key(&id) => {
                seen.entry(id).or_default().extend(glyphs.map(|g| (g, operator)));
            }
            _ => stray |= flagged,
        }
    }
    let states: BTreeMap<ContentObjectId, State> = drawing
        .starts
        .iter()
        .filter_map(|&(offset, state)| object_at(offset).map(|(_, id)| (id, state)))
        .collect();
    form.candidate |= candidate;
    form.stray |= stray;
    for (id, slot) in &mut form.texts {
        let drawn = seen.remove(id).unwrap_or_default();
        let glyphs: Vec<_> = drawn
            .iter()
            .filter_map(|&(g, _)| hidden.text.glyphs.get(g))
            .map(page::as_read)
            .collect();
        // A glyph goes by low contrast, size or a cover; invisible, clipped and off-page text
        // is not what this removes, so a drawing that hides it so differs. Under a blend, its
        // colour on the page can't be told, so it isn't low contrast either.
        let counts = |r: &&str| *r != "off-page" && !(drawing.blended && *r == "low-contrast");
        let reasons: Vec<Option<&'static str>> = drawn
            .iter()
            .map(|&(g, _)| page::text_reason(hidden.reasons.get(g).copied().flatten()).filter(counts))
            .collect();
        let text = slot.get_or_insert_with(|| Text {
            operators: drawn.iter().map(|&(_, op)| op).collect(),
            glyphs: glyphs.clone(),
            everywhere: vec![true; glyphs.len()],
            why: vec![BTreeSet::new(); glyphs.len()],
            hidden: false,
            states: BTreeSet::new(),
            stuck: false,
        });
        text.stuck |= text.glyphs != glyphs;
        for ((everywhere, why), reason) in text.everywhere.iter_mut().zip(&mut text.why).zip(&reasons) {
            *everywhere &= reason.is_some();
            why.extend(*reason);
        }
        text.hidden |= reasons.iter().any(Option::is_some);
        match states.get(id) {
            Some(&state) if text.states.contains(&state) || text.states.len() < STATES => {
                text.states.insert(state);
            }
            _ => text.stuck = true,
        }
    }
}

/// A form's IR with its text objects that show something; `None` when it can't be read or
/// shows no text.
fn read(doc: &laminapdf_model::Document, shared: &Shared, budget: &Budget) -> Result<Option<Form>> {
    let Some(ir) = streams::read(doc, shared.object, &shared.stream, budget)? else {
        return Ok(None);
    };
    budget.spend(ir.operators().len())?;
    let owners = crate::content::object_owners(&ir);
    let mut texts = BTreeMap::new();
    let mut shows = false;
    for (i, op) in ir.operators().iter().enumerate() {
        if !matches!(op.operator().keyword(), b"Tj" | b"TJ" | b"'" | b"\"") {
            continue;
        }
        shows = true;
        if let Some(object) = owners.get(i).copied().flatten().and_then(|o| ir.objects().get(o))
            && object.kind() == ContentObjectKind::Text
        {
            texts.insert(object.id(), None);
        }
    }
    Ok(shows.then_some(Form {
        ir,
        owners,
        texts,
        candidate: false,
        stray: false,
    }))
}

/// What every page draws of the forms among `streams`; `None` when a page can't be read to the
/// end, since what it draws is then unknown.
fn drawings(
    doc: &laminapdf_model::Document,
    streams: &BTreeMap<u32, Shared>,
    budget: &Budget,
) -> Result<Option<(BTreeMap<u32, Form>, States)>> {
    let mut forms: BTreeMap<u32, Option<Form>> = BTreeMap::new();
    let mut spy = Spy::default();
    for page in super::page_list(doc)?.iter() {
        spy.drawings.clear();
        spy.open.clear();
        spy.shows = 0;
        spy.operators = 0;
        let hidden = match laminapdf_extract::hidden_glyphs(doc, &page, &mut spy, &CancelToken::new()) {
            Ok(hidden) => hidden,
            Err(ExtractError::Document(e)) if e.must_propagate() => return Err(e.into()),
            Err(_) => {
                budget.spend(spy.operators)?;
                return Ok(None);
            }
        };
        budget.spend(spy.operators.saturating_add(hidden.text.glyphs.len()))?;
        let mut shows: BTreeMap<u32, std::ops::Range<usize>> = BTreeMap::new();
        for (index, glyph) in hidden.text.glyphs.iter().enumerate() {
            shows.entry(glyph.show).or_insert(index..index).end = index + 1;
        }
        for drawing in &spy.drawings {
            budget.charge()?;
            let known = match forms.entry(drawing.form) {
                std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    let form = match streams.get(&drawing.form) {
                        Some(shared) => read(doc, shared, budget)?,
                        None => None,
                    };
                    slot.insert(form)
                }
            };
            if let Some(form) = known {
                budget.spend(form.texts.len().saturating_add(drawing.shows.len()))?;
                digest(form, drawing, &hidden, &shows);
            }
        }
    }
    let forms = forms.into_iter().filter_map(|(n, f)| Some((n, f?))).collect();
    Ok(Some((forms, spy.states)))
}

/// Whether `value` is or can hold a reference; only such values are walked and charged.
const fn holds(value: &Object) -> bool {
    matches!(value, Object::Ref(_) | Object::Array(_) | Object::Dict(_))
}

/// Notes in `found` each of `forms` that `value` names anywhere but in an `/XObject` resource
/// dictionary: there something other than a `Do` in content may draw it. `slots` is set while
/// `value` is such a dictionary. The structure tree's references to a form's content
/// (`/Stm`, `/Obj`) and an application's private data (`/PieceInfo`) draw nothing.
fn named_outside(
    value: &Object,
    slots: bool,
    forms: &BTreeMap<u32, Shared>,
    budget: &Budget,
    depth: usize,
    found: &mut Vec<u32>,
) -> Result<()> {
    if depth > walk::MAX_DEPTH {
        return Err(crate::error::Error::SanitiseLimit);
    }
    match value {
        Object::Ref(r) if !slots && forms.contains_key(&r.num) => found.push(r.num),
        Object::Array(items) => {
            for item in items.iter().filter(|i| holds(i)) {
                budget.charge()?;
                named_outside(item, false, forms, budget, depth + 1, found)?;
            }
        }
        Object::Dict(_) | Object::Stream(_) => {
            let Some(dict) = walk::dict_of(value) else {
                return Ok(());
            };
            let kind = dict.get_name("Type");
            for (key, v) in dict.iter().filter(|(_, v)| holds(v)) {
                budget.charge()?;
                let content_item = matches!((kind, key.as_bytes()), (Some(b"MCR"), b"Stm") | (Some(b"OBJR"), b"Obj"));
                if content_item || key.as_bytes() == b"PieceInfo" {
                    continue;
                }
                // A slot's reference draws only through a `Do`; a direct value in it is read on.
                if slots && matches!(v, Object::Ref(_)) {
                    continue;
                }
                if key.as_bytes() == b"XObject" {
                    if let Object::Dict(_) = v {
                        named_outside(v, true, forms, budget, depth + 1, found)?;
                    }
                    if matches!(v, Object::Dict(_) | Object::Ref(_)) {
                        continue;
                    }
                }
                named_outside(v, false, forms, budget, depth + 1, found)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The numbers of the objects that are an `/XObject` resource dictionary of their own.
fn xobject_dicts(doc: &laminapdf_model::Document, reached: &BTreeSet<u32>, budget: &Budget) -> Result<BTreeSet<u32>> {
    let mut out = BTreeSet::new();
    for &num in reached {
        let Some(object) = tolerant(doc.object(num))? else {
            continue;
        };
        let mut copy = (*object).clone();
        walk::each_dict(&mut copy, budget, &mut |dict| {
            out.extend(dict.get("XObject").and_then(walk::number));
            Ok(false)
        })?;
    }
    Ok(out)
}

/// Whether `ir` draws an `XObject` by name.
fn draws_any(ir: &ContentOps) -> bool {
    ir.operators().iter().any(|op| op.operator().keyword() == b"Do")
}

/// Whether a stream that is neither a form nor a pattern by its dictionary may still be drawn
/// as content: it has `/Resources` or a `/BBox`, and is no image or shading.
fn draws_as_content(dict: &Dict) -> bool {
    (dict.contains_key("Resources") || dict.contains_key("BBox"))
        && dict.get_name("Subtype") != Some(b"Image")
        && !dict.contains_key("ShadingType")
        && !dict.contains_key("PatternType")
}

/// The forms something other than a page's content may draw: those an annotation appearance, a
/// soft mask or any other entry outside the resources names, those a tiling pattern, a glyph
/// procedure or a page outside the page tree (a template) draws, and all those they draw in
/// turn. `None` when one of them draws by names that can't be resolved, so it may be any form.
fn elsewhere(
    doc: &laminapdf_model::Document,
    streams: &BTreeMap<u32, Shared>,
    others: &[Shared],
    budget: &Budget,
) -> Result<Option<BTreeSet<u32>>> {
    let reached = walk::reachable(doc, budget, None)?;
    let slots = xobject_dicts(doc, &reached, budget)?;
    let pages: BTreeSet<u32> = super::page_list(doc)?
        .iter()
        .filter_map(|p| p.cos().obj_ref.map(|r| r.num))
        .collect();
    // Appearances by their own list too: an appearance state may be named anything.
    let appearances = streams::appearances(doc, budget)?;
    let mut roots: Vec<u32> = appearances.iter().copied().collect();
    for &num in &reached {
        let Some(object) = tolerant(doc.object(num))? else {
            continue;
        };
        named_outside(&object, slots.contains(&num), streams, budget, 0, &mut roots)?;
        // A viewer draws an appearance or a soft mask's group whether or not its stream says
        // it is a form.
        if let Object::Stream(stream) = &*object
            && !streams.contains_key(&num)
            && (appearances.contains(&num) || draws_as_content(&stream.dict))
        {
            let Some(ir) = streams::read(doc, walk::object_ref(doc, num), stream, budget)? else {
                return Ok(None);
            };
            let resources = streams::sub_dict(doc, &stream.dict, "Resources")?;
            if !add_drawn(doc, &ir, resources.as_ref(), budget, &mut roots)? {
                return Ok(None);
            }
        }
        let Some(dict) = object.as_dict() else { continue };
        if !matches!(dict.get_name("Type"), Some(b"Page" | b"Template")) || pages.contains(&num) {
            continue;
        }
        let Some(contents) = dict.get("Contents") else { continue };
        let parts = match tolerant(doc.cos().deref(contents))?.as_deref() {
            Some(Object::Array(items)) => items.clone(),
            _ => vec![contents.clone()],
        };
        let resources = streams::sub_dict(doc, dict, "Resources")?;
        for part in parts {
            budget.charge()?;
            let Some(Object::Stream(stream)) = tolerant(doc.cos().deref(&part))?.as_deref().cloned() else {
                continue;
            };
            let Some(ir) = streams::read(doc, ObjRef::new(num, 0), &stream, budget)? else {
                return Ok(None);
            };
            if !add_drawn(doc, &ir, resources.as_ref(), budget, &mut roots)? {
                return Ok(None);
            }
        }
    }
    for shared in others {
        let Some(ir) = streams::read(doc, shared.object, &shared.stream, budget)? else {
            return Ok(None);
        };
        if !add_drawn(doc, &ir, shared.resources.as_deref(), budget, &mut roots)? {
            return Ok(None);
        }
    }
    let mut found = BTreeSet::new();
    while let Some(num) = roots.pop() {
        budget.charge()?;
        if !found.insert(num) {
            continue;
        }
        let Some(shared) = streams.get(&num) else { continue };
        let Some(ir) = streams::read(doc, shared.object, &shared.stream, budget)? else {
            return Ok(None);
        };
        if !add_drawn(doc, &ir, shared.resources.as_deref(), budget, &mut roots)? {
            return Ok(None);
        }
    }
    Ok(Some(found))
}

/// Adds what `ir` draws to `roots`; `false` when it draws and has no resources to say what.
fn add_drawn(
    doc: &laminapdf_model::Document,
    ir: &ContentOps,
    resources: Option<&Dict>,
    budget: &Budget,
    roots: &mut Vec<u32>,
) -> Result<bool> {
    budget.spend(ir.operators().len())?;
    if resources.is_none() && draws_any(ir) {
        return Ok(false);
    }
    roots.extend(streams::drawn(doc, ir, resources, budget)?);
    Ok(true)
}

/// The form's IR with each text object in the `k`th of the states it is drawn in.
fn with_states(form: &Form, states: &States, number: u32, k: usize) -> Option<ContentOps> {
    let mut ir = form.ir.clone();
    // Each state by the offset it was seen at, which is the object's first operator.
    for (&(_, offset), known) in states.range((number, 0)..=(number, usize::MAX)) {
        let operator = form.ir.operator_at(offset)?;
        let object = form
            .owners
            .get(operator)
            .copied()
            .flatten()
            .and_then(|o| form.ir.objects().get(o))
            .filter(|o| o.operators().start == operator);
        let Some(object) = object else {
            continue;
        };
        let Some(text) = form.texts.get(&object.id()).and_then(Option::as_ref) else {
            continue;
        };
        let key = text.states.iter().nth(k).or_else(|| text.states.last())?;
        ir.set_object_state(object.id(), known.get(key)?.clone());
    }
    Some(ir)
}

/// The bytes the form is written as with `plan`'s removal, as a drawing sees it that begins
/// each text object in the `k`th of its states; `None` when the removal refuses there.
fn written(form: &Form, plan: &Plan, states: &States, number: u32, k: usize) -> Option<Vec<u8>> {
    let mut ir = with_states(form, states, number, k)?;
    if !ir.remove_content(&plan.removal).is_empty() {
        return None;
    }
    Some(
        ir.encode_every_part()
            .parts
            .iter()
            .filter_map(|p| p.bytes())
            .flat_map(<[u8]>::to_vec)
            .collect(),
    )
}

/// Whether some text a drawing of the form hides stays after `plan`.
fn keeps(form: &Form, plan: &Plan) -> bool {
    form.stray
        || form.texts.iter().any(|(id, text)| {
            let Some(text) = text else { return false };
            let removed = plan.removal.objects.contains(id) || plan.removal.glyphs.contains_key(id);
            if text.stuck || !removed {
                return text.hidden;
            }
            text.why
                .iter()
                .zip(&text.everywhere)
                .any(|(why, everywhere)| !why.is_empty() && !everywhere)
        })
}

/// A planned edit of one form.
struct Edit {
    form: u32,
    plan: Plan,
    ir: ContentOps,
}

/// What judging every drawing of every form found.
#[derive(Default)]
struct Judged {
    edits: Vec<Edit>,
    /// The forms that keep text some drawing hides.
    kept: BTreeSet<u32>,
}

/// Plans one form's edit from what its drawings showed: the edit, if there is one, and whether
/// some of the text a drawing hides stays.
fn plan_form(
    doc: &laminapdf_model::Document,
    shared: &Shared,
    form: &Form,
    states: &States,
    budget: &Budget,
) -> Result<(Option<Edit>, bool)> {
    let number = shared.object.num;
    let place = Place::of(number);
    let mut plan = Plan::default();
    let mut staying = Vec::new();
    let mut blanked: BTreeMap<ContentObjectId, Vec<(usize, usize)>> = BTreeMap::new();
    let mut variants = 1;
    // One set of encoders for the form, each font read with every code the form shows in it.
    let mut encoders = page::Encoders::default();
    let used: Vec<page::Read> = form
        .texts
        .values()
        .flatten()
        .flat_map(|t| t.glyphs.iter().copied())
        .collect();
    budget.spend(used.len())?;
    let Some(first) = with_states(form, states, number, 0) else {
        return Ok((None, true));
    };
    let mut covered_gaps = 0;
    for object in form.ir.objects() {
        budget.charge()?;
        let id = object.id();
        // A text object that goes in part or whole: every drawing agrees on what it shows,
        // hides some of it, and none clips with it.
        let text = form
            .texts
            .get(&id)
            .and_then(Option::as_ref)
            .filter(|t| !t.stuck && t.everywhere.contains(&true) && t.states.iter().all(|s| s.0 < 4));
        let Some(text) = text else {
            staying.push(id);
            continue;
        };
        // The reasons of the glyphs that go.
        let reasons: BTreeSet<&str> = text
            .why
            .iter()
            .zip(&text.everywhere)
            .filter(|(_, goes)| **goes)
            .flat_map(|(why, _)| why.iter().copied())
            .collect();
        let items = reasons
            .iter()
            .map(|r| place.item(RemovedKind::HiddenText, None, r))
            .collect();
        // A form's text isn't laid out again, so covered text leaves a gap as wide as it was,
        // in its own object or before the next one, which the producer placed after it.
        covered_gaps += usize::from(reasons.contains("covered"));
        if text.everywhere.iter().all(|g| *g) {
            delete(&mut plan, &first, id, items, place, &mut staying);
        } else {
            match encoders.encoded(doc, &text.glyphs, &used)? {
                Some(shown) if first.glyph_refusal(id, &shown, &text.everywhere).is_none() => {
                    plan.removal.glyphs.insert(id, (shown, text.everywhere.clone()));
                    plan.items.insert(id, items);
                    // The sweep reads only each glyph's operator, not its number on a page.
                    blanked.insert(id, text.operators.iter().map(|&op| (0, op)).collect());
                }
                _ => {
                    staying.push(id);
                    continue;
                }
            }
        }
        variants = variants.max(text.states.len());
    }
    // What stays is listed by the pages that hide it.
    plan.kept.clear();
    plan.keep(KeptKind::CoveredTextWidth, place.holder, place.index, covered_gaps);
    if plan.removal.is_empty() {
        let kept = keeps(form, &plan);
        return Ok((None, kept));
    }
    let visible = vec![Visibility::Visible; form.ir.marked().len()];
    page::sweep(&mut plan, &form.ir, &visible, &staying, &form.owners, &blanked, place);
    alternates::named_lists(doc, &form.ir, shared.resources.as_deref(), &mut plan, place, false)?;
    // Written for each state the text is drawn in, the bytes must be the same.
    let mut bytes = None;
    for k in 0..variants {
        budget.spend(form.ir.operators().len())?;
        let now = written(form, &plan, states, number, k);
        if now.is_none() || bytes.as_ref().is_some_and(|known| Some(known) != now.as_ref()) {
            return Ok((None, true));
        }
        bytes = now;
    }
    let kept = keeps(form, &plan);
    Ok((
        Some(Edit {
            form: number,
            plan,
            ir: first,
        }),
        kept,
    ))
}

/// Judges every drawing of every form and plans the edits.
fn judge(doc: &laminapdf_model::Document, budget: &Budget) -> Result<Judged> {
    let (all, _) = streams::collect(doc, budget)?;
    let (forms, others): (Vec<Shared>, Vec<Shared>) = all.into_iter().partition(|s| s.role == Role::Form);
    let forms: BTreeMap<u32, Shared> = forms.into_iter().map(|s| (s.object.num, s)).collect();
    let mut out = Judged::default();
    let Some((drawn, states)) = drawings(doc, &forms, budget)? else {
        return Ok(out);
    };
    if !drawn.values().any(|f| f.candidate) {
        return Ok(out);
    }
    let elsewhere = elsewhere(doc, &forms, &others, budget)?;
    for (number, form) in drawn.iter().filter(|(_, f)| f.candidate) {
        let Some(shared) = forms.get(number) else { continue };
        if elsewhere.as_ref().is_none_or(|e| e.contains(number)) {
            out.kept.insert(*number);
            continue;
        }
        let (edit, keeps) = plan_form(doc, shared, form, &states, budget)?;
        if keeps {
            out.kept.insert(*number);
        }
        out.edits.extend(edit);
    }
    Ok(out)
}

/// What editing the forms' hidden text did.
#[derive(Debug, Default)]
pub(super) struct Outcome {
    /// The forms that lost content.
    pub(super) edited: BTreeSet<u32>,
    /// The forms that keep text some drawing hides.
    pub(super) kept: BTreeSet<u32>,
}

/// Removes from each form the text every drawing of it hides, in passes (see
/// [`super::PASSES`]).
pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    after: &mut Aftermath,
    budget: &Budget,
) -> Result<Outcome> {
    let mut outcome = Outcome::default();
    for _ in 0..super::PASSES {
        let judged = judge(doc, budget)?;
        outcome.kept = judged.kept;
        if judged.edits.is_empty() {
            break;
        }
        let (all, _) = streams::collect(doc, budget)?;
        let shared: BTreeMap<u32, Shared> = all.into_iter().map(|s| (s.object.num, s)).collect();
        for Edit { form, plan, ir } in judged.edits {
            let Some(stream) = shared.get(&form) else { continue };
            // The IR was written once to compare; it is written again into the document.
            streams::write(doc, stream, plan, ir, report, after, budget)?;
            outcome.edited.insert(form);
        }
    }
    Ok(outcome)
}

/// How many removals judging the forms again would still make, but in the forms `kept`.
pub(super) fn residue(doc: &laminapdf_model::Document, kept: &BTreeSet<u32>, budget: &Budget) -> Result<usize> {
    Ok(judge(doc, budget)?
        .edits
        .iter()
        .filter(|e| !kept.contains(&e.form))
        .map(|e| e.plan.size())
        .sum())
}
