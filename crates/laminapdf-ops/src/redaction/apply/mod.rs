//! Applying redaction marks (E12 plan §2, §3), behind `cfg(laminapdf_unstable_redaction)` until
//! redaction is complete: the glyphs [`redaction_selection`](super::redaction_selection) takes go from the
//! page's own content, the rest of each line they were on is laid out again so no position
//! holds the removed width (§3.2), the overlay is drawn as a stream of its own (§3.7), and the
//! applied marks leave the file.
//!
//! A Form `XObject` a mark reaches is copied into the page for that one drawing and edited
//! there ([`copies`], plan §3.3); once every page is done, the draw graph decides which of the
//! objects applying replaced still draw somewhere, and the rest leave the file ([`graph`]).
//!
//! What this part does not remove yet, and why the op stays gated: paths, shadings, patterns,
//! images and annotation appearances under a mark (plan §3.4, §3.5), the text in other layers
//! (comments, fields, metadata, bookmarks, tags, fonts: §3.6, §4) and earlier revisions (§6).
//! It refuses (`redaction-incomplete`) what it can't remove safely: a form it can't copy, text
//! it can't read or place, text outside a text object, clipping text, and content it can't
//! parse.

mod copies;
mod graph;
mod layers;
mod layout;
mod lines;
mod marks;
mod overlay;
mod relayout;
mod written;

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, ContentOwner, PageContentWriter, Removal, ShownGlyph, Tee};
use laminapdf_cos::{Dict, Object};
use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, PageId};
use laminapdf_text::TextExtractor;
use serde::{Deserialize, Serialize};

use super::geometry::{Quad, convex, flat, overlaps, rect_quad, strictly_inside};
use super::{SelectionWarning, Selector, Shows};
use crate::annot::{Redact, RedactArea, every_annotation, object_dict, remove_annotations};
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::wire;
use layout::V;
use overlay::{OverlayBox, overlay};
use relayout::Relayout;
use written::{area_boxes, removal};

/// Applies redaction marks: removes the text under them from the page content, lays out the
/// rest of each line they were on again with a fixed 2 em gap per removed stretch, draws the
/// overlay, and removes the marks (E12 plan §2, §3).
///
/// Only behind `cfg(laminapdf_unstable_redaction)` until redaction is complete: it doesn't yet remove what
/// paths, images, forms and the other layers hold.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct ApplyRedactions {
    /// The accepted marks to apply, by ID: never "all accepted", so a replayed log applies the
    /// same ones.
    #[serde(with = "wire::annot_ids")]
    #[cfg_attr(feature = "tsify", tsify(type = "string[]"))]
    pub marks: Vec<AnnotId>,
    /// The terms the person confirmed, to scrub from the layers outside the page content
    /// (plan §4); carried, not used yet.
    #[serde(default)]
    pub terms: Vec<String>,
}

impl ApplyRedactions {
    /// The op that applies `marks`, with `terms` to scrub elsewhere.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn new(marks: Vec<AnnotId>, terms: Vec<String>) -> Self {
        Self { marks, terms }
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        let all = every_annotation(doc)?;
        let work = Work::new();
        let listed: BTreeMap<&AnnotId, (usize, &AnnotLink)> = all
            .iter()
            .enumerate()
            .flat_map(|(page, (_, annots))| annots.iter().map(move |a| (&a.id, (page, a))))
            .collect();
        let mut by_page: BTreeMap<usize, Vec<Redact>> = BTreeMap::new();
        let mut applied: Vec<AnnotId> = Vec::new();
        let mut seen: BTreeSet<&AnnotId> = BTreeSet::new();
        for id in &self.marks {
            if !seen.insert(id) {
                continue;
            }
            let (index, mark) = find_mark(doc, listed.get(id).copied(), id)?;
            by_page.entry(index).or_default().push(mark);
            applied.push(id.clone());
        }
        let language = super::language(doc)?;
        let mut pages = Vec::new();
        let mut originals = BTreeSet::new();
        for (index, marks) in &by_page {
            let done = redact_page(doc, *index, marks, language.as_deref(), &work)?;
            pages.push(done.id);
            originals.extend(done.originals);
        }
        let links: Vec<marks::Link> = all.iter().flat_map(|(_, a)| a).map(marks::Link::of).collect();
        let doomed = marks::doomed(&links, &applied, &mut || work.spend(1))?;
        originals.extend(appearances_of(doc, &doomed)?);
        for page in remove_annotations(doc, &all, &doomed)? {
            if !pages.contains(&page) {
                pages.push(page);
            }
        }
        let boxes: BTreeMap<usize, Vec<[f64; 4]>> = by_page
            .iter()
            .map(|(index, marks)| (*index, marks.iter().filter_map(|m| user_box(&m.area)).collect()))
            .collect();
        if let Some(&first) = by_page.keys().next() {
            graph::settle(doc, &originals, &boxes, first)?;
        }
        Ok(Effect {
            pages,
            removed: true,
            also_deleted: doomed.into_iter().filter(|id| !applied.contains(id)).collect(),
            ..Effect::default()
        })
    }
}

/// The upright box round a mark's area, in user space.
fn user_box(area: &RedactArea) -> Option<[f64; 4]> {
    let points: Vec<(f64, f64)> = area.quads().iter().flatten().map(|p| (p.x, p.y)).collect();
    super::geometry::bounds(points)
}

/// The appearance streams (and `/RO` overlay forms) of the annotations `doomed`, which leave
/// with them: originals the draw graph keeps only where something else draws them.
fn appearances_of(doc: &laminapdf_model::Document, doomed: &[AnnotId]) -> Result<BTreeSet<u32>> {
    let mut out = BTreeSet::new();
    for id in doomed {
        let Some(object) = id.as_lamina_id().obj_ref() else {
            continue;
        };
        let Some(dict) = object_dict(doc, object)? else {
            continue;
        };
        out.extend(dict.get("RO").and_then(Object::as_ref).map(|r| r.num));
        let Some(ap) = dict.get("AP") else { continue };
        let Some(ap) = laminapdf_cos::tolerant(doc.cos().deref(ap))?.and_then(|o| o.as_dict().cloned()) else {
            continue;
        };
        for (_, value) in ap.iter() {
            out.extend(value.as_ref().map(|r| r.num));
            if let Some(Object::Dict(states)) = laminapdf_cos::tolerant(doc.cos().deref(value))?.as_deref() {
                out.extend(states.iter().filter_map(|(_, s)| s.as_ref()).map(|r| r.num));
            }
        }
    }
    Ok(out)
}

/// The page (by position) and keys of the mark `id`.
///
/// # Errors
/// `redaction-mark-missing` when no page lists it, it isn't a `Redact` annotation, or its keys
/// give no area.
fn find_mark(
    doc: &laminapdf_model::Document,
    listed: Option<(usize, &AnnotLink)>,
    id: &AnnotId,
) -> Result<(usize, Redact)> {
    let missing = || Error::RedactionMarkMissing(id.clone());
    let (index, link) = listed.ok_or_else(missing)?;
    if link.subtype != AnnotSubtype::Redact {
        return Err(missing());
    }
    let object = id.as_lamina_id().obj_ref().ok_or_else(missing)?;
    let dict: Dict = object_dict(doc, object)?.ok_or_else(missing)?;
    let mark = Redact::read(&dict).ok_or_else(missing)?;
    Ok((index, mark))
}

/// The work one apply may do: every glyph read, every line laid out and every neighbour
/// compared costs a step, so a page built to make the layout quadratic ends with
/// `limit-exceeded` instead of running on.
struct Work {
    left: std::cell::Cell<usize>,
}

/// How many steps [`Work`] allows: far past a long document's text.
const WORK_LIMIT: usize = 50_000_000;

impl Work {
    const fn new() -> Self {
        Self {
            left: std::cell::Cell::new(WORK_LIMIT),
        }
    }

    fn spend(&self, steps: usize) -> Result<()> {
        let left = self.left.get().checked_sub(steps);
        self.left.set(left.unwrap_or(0));
        left.map(|_| ()).ok_or(Error::Cos(laminapdf_cos::Error::LimitExceeded {
            limit: laminapdf_cos::Limit::ContentOperators,
            at: None,
        }))
    }
}

/// What applying reads of a page: its IR (recorded), its text and its selection.
struct Read {
    ir: ContentOps,
    text: laminapdf_text::PageText,
    selector: Selector,
}

/// Reads `page`'s content and text in one walk.
fn read(doc: &laminapdf_model::Document, page: &laminapdf_model::Page<'_>, index: usize) -> Result<Read> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let frame = page.frame()?;
    let mut ir = match ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) {
        Ok(ir) => ir,
        Err(e) if e.must_propagate() => return Err(e.into()),
        Err(_) => return Err(incomplete("its content can't be parsed")),
    };
    let mut shows = Shows::default();
    let text = {
        let mut recorder = ir.recorder(frame);
        match TextExtractor::new().page_with(doc, page, &mut Tee(&mut recorder, &mut shows)) {
            Ok(text) => text,
            Err(e) if e.must_propagate() => return Err(e.into()),
            Err(_) => return Err(incomplete("its text can't be read")),
        }
    };
    let selector = Selector::from_text(frame, &text, &shows);
    Ok(Read { ir, text, selector })
}

/// One quad of a mark, in page space.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MarkQuad {
    quad: Quad,
    /// The mark is an area (else text).
    area: bool,
    /// Which of the page's marks it belongs to.
    mark: usize,
}

/// The quads of the page's marks, in page space.
fn mark_quads(selector: &Selector, marks: &[Redact]) -> Vec<MarkQuad> {
    marks
        .iter()
        .enumerate()
        .flat_map(|(mark, redact)| {
            let area = matches!(redact.area, RedactArea::Area { .. });
            redact.area.quads().into_iter().map(move |q| MarkQuad {
                quad: selector.page_quad(&crate::annot::geom::acrobat_order(q)),
                area,
                mark,
            })
        })
        .collect()
}

/// Where a glyph of the page is in the content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Place {
    /// The text object of the page's own content that shows it, by position in
    /// [`ContentOps::objects`]; `None` for a glyph a form shows or one outside every text object.
    object: Option<usize>,
    /// Its position among that text object's glyphs.
    position: usize,
    /// The operator of the page's content that shows it; `None` when a form shows it.
    operator: Option<usize>,
    /// A form shows it.
    in_form: bool,
}

/// Where each glyph of the page is in the content, and each text object's glyphs.
struct Places {
    glyphs: Vec<Place>,
    /// Each text object's glyphs, in order.
    members: BTreeMap<usize, Vec<usize>>,
}

impl Places {
    fn new(ir: &ContentOps, text: &laminapdf_text::PageText) -> Self {
        let owner = crate::content::object_owners(ir);
        let shows = ir.show_places();
        let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let glyphs = text
            .glyphs
            .iter()
            .enumerate()
            .map(|(index, glyph)| {
                let show = usize::try_from(glyph.show).ok().and_then(|s| shows.get(s));
                let in_form = show.is_some_and(|p| p.in_form);
                let operator = show.and_then(|p| p.operator).filter(|_| !in_form);
                let object = operator
                    .and_then(|op| owner.get(op).copied().flatten())
                    .filter(|&o| ir.objects().get(o).is_some_and(|o| o.kind() == ContentObjectKind::Text));
                let position = object.map_or(0, |o| {
                    let list = members.entry(o).or_default();
                    list.push(index);
                    list.len() - 1
                });
                Place {
                    object,
                    position,
                    operator,
                    in_form,
                }
            })
            .collect();
        Self { glyphs, members }
    }

    /// Where glyph `g` is; nowhere for a glyph the page doesn't have.
    fn of(&self, g: usize) -> Place {
        self.glyphs.get(g).copied().unwrap_or_default()
    }

    /// The glyphs of text object `object`, in order.
    fn members(&self, object: usize) -> &[usize] {
        self.members.get(&object).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Refuses a page where a glyph kept in a rewritten text object, which the layout didn't place
/// again, follows a removed one in content order with nothing placing it but the pen: no line
/// move (`Td`, `TD`, `T*`, `'`, `"`), text matrix (`Tm`) or `BT` between them. Its place is where
/// the removed text ended plus a jump (a `TJ` number, a rise, a tab), so it holds the width,
/// whatever line or column it ends up on. Invisible text over a scan keeps its place (§3.2).
fn nothing_kept_from_the_pen(
    ir: &ContentOps,
    places: &Places,
    after: &Relayout<'_>,
    gone: &BTreeSet<usize>,
    work: &Work,
    index: usize,
) -> Result<()> {
    for &object in after.splits.keys() {
        let mut after_gone = false;
        let mut previous: Option<usize> = None;
        for &g in places.members(object) {
            let operator = places.of(g).operator;
            if let (Some(from), Some(to)) = (previous, operator)
                && from != to
            {
                work.spend(to.saturating_sub(from))?;
                if placed_between(ir, from, to) {
                    after_gone = false;
                }
            }
            previous = operator.or(previous);
            if gone.contains(&g) {
                after_gone = true;
            } else if after_gone && !after.moved.contains_key(&g) && !after.under_scan.contains(&g) {
                return Err(Error::RedactionIncomplete {
                    page: index,
                    reason: "text placed from the pen after a removed stretch stays where it was",
                });
            }
        }
    }
    Ok(())
}

/// Whether the operators after `from` up to `to` (a show) place the text anew: a line move, a
/// text matrix or a new text object, or `to` itself moves to the next line.
fn placed_between(ir: &ContentOps, from: usize, to: usize) -> bool {
    let places =
        |op: &laminapdf_content::ContentOp| matches!(op.operator().keyword(), b"Td" | b"TD" | b"T*" | b"Tm" | b"BT");
    let moves = |op: &laminapdf_content::ContentOp| matches!(op.operator().keyword(), b"'" | b"\"");
    ir.operators().get(from + 1..to).unwrap_or_default().iter().any(places) || ir.operators().get(to).is_some_and(moves)
}

/// Refuses a text mark whose quads cross (no way of reading their corners goes round them) or
/// cover the middle of a visible glyph the mark didn't take: the box drawn over it would hide
/// text that stays in the file.
fn text_marks_take_what_they_cover(
    text: &laminapdf_text::PageText,
    quads: &[MarkQuad],
    taken: &BTreeSet<usize>,
    work: &Work,
    index: usize,
) -> Result<()> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    // A flat quad (no area) takes nothing and hides nothing.
    for mark in quads.iter().filter(|m| !m.area && !flat(&m.quad)) {
        if !convex(&mark.quad) {
            return Err(incomplete("a text mark's corners cross or turn inward"));
        }
        work.spend(text.glyphs.len())?;
        let left_under = text.glyphs.iter().enumerate().any(|(g, t)| {
            let middle = t
                .quad
                .iter()
                .fold((0.0, 0.0), |(x, y), p| (x + p.x.get() / 4.0, y + p.y.get() / 4.0));
            !t.invisible && !taken.contains(&g) && strictly_inside(&mark.quad, middle)
        });
        if left_under {
            return Err(incomplete("a text mark covers text it doesn't take"));
        }
    }
    Ok(())
}

/// A text object being written again: its glyphs, as the IR takes them, and each one's
/// natural advance; `None` when its codes can't be read glyph by glyph, so all of it goes.
type Split = Option<(Vec<ShownGlyph>, Vec<[f64; 2]>)>;

/// A page applying has finished: its ID, and the objects it no longer draws that it drew
/// before or along the way (content streams, copied forms).
struct PageDone {
    id: PageId,
    originals: BTreeSet<u32>,
}

/// Every content stream page `index` draws now (and the array holding them, when that is an
/// object of its own).
fn contents_of(doc: &laminapdf_model::Document, index: usize) -> Result<BTreeSet<u32>> {
    let pages = doc.pages()?;
    let Some(page) = pages.get(index) else {
        return Ok(BTreeSet::new());
    };
    let Some(contents) = page.cos().dict.get("Contents") else {
        return Ok(BTreeSet::new());
    };
    let mut out: BTreeSet<u32> = contents.as_ref().map(|r| r.num).into_iter().collect();
    if let Some(Object::Array(items)) = laminapdf_cos::tolerant(doc.cos().deref(contents))?.as_deref() {
        out.extend(items.iter().filter_map(Object::as_ref).map(|r| r.num));
    }
    Ok(out)
}

/// Copies into page `index` each form its marks reach and drops its PostScript `XObject`s
/// ([`copies`]), round after round until none is left (a copy may hold another form a mark
/// reaches), at most as deep as the reader follows forms. Returns the forms copied and the
/// clips the copies kept.
fn copy_reached_forms(
    doc: &mut laminapdf_model::Document,
    index: usize,
    marks: &[Redact],
    language: Option<&str>,
    work: &Work,
    streams: &mut BTreeSet<u32>,
) -> Result<copies::Copied> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let areas: Vec<RedactArea> = marks.iter().map(|m| m.area.clone()).collect();
    let mut all = copies::Copied::default();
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
            (
                copies::reached(doc, page.resources(), &read, &quads, &taken, work)?,
                read.ir,
            )
        };
        if reached.is_empty() {
            return Ok(all);
        }
        if round == depth {
            return Err(incomplete("its forms nest deeper than the reader follows"));
        }
        let copied = copies::copy(doc, index, ir, &reached, work)?;
        all.originals.extend(copied.originals);
        all.clips.extend(copied.clips);
        streams.extend(contents_of(doc, index)?);
    }
    Ok(all)
}

/// Takes out of page `index`'s own resources every name its content no longer uses: the forms
/// it copied, and what only the removed text drew. Left alone when something the page draws
/// reads the page's resources for want of its own.
fn prune_resources(doc: &mut laminapdf_model::Document, index: usize) -> Result<()> {
    let (cos_page, unused) = {
        let pages = doc.pages()?;
        let Some(page) = pages.get(index) else { return Ok(()) };
        let Some(resources) = page.resources() else {
            return Ok(());
        };
        if crate::content::borrows_resources(doc, resources) || lends_to_groups(doc, resources)? {
            return Ok(());
        }
        let Ok(ir) = ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) else {
            return Ok(());
        };
        let used = ir.resource_names();
        let mut unused = BTreeSet::new();
        for category in [
            "XObject",
            "Font",
            "ExtGState",
            "Shading",
            "Pattern",
            "ColorSpace",
            "Properties",
        ] {
            let Some(value) = resources.get(category) else { continue };
            let Some(entries) = laminapdf_cos::tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned())
            else {
                continue;
            };
            for (name, _) in entries.iter() {
                let named = laminapdf_content::ResourceName::new(category, name.clone());
                if !used.contains(&named) {
                    unused.insert(named);
                }
            }
        }
        (page.cos().clone(), unused)
    };
    if unused.is_empty() {
        return Ok(());
    }
    PageContentWriter::new(doc.cos_mut().edit(), &cos_page)?.remove_resources(&unused)?;
    Ok(())
}

/// Whether a pattern or a soft mask's group that `resources` name has no resources of its own,
/// and so may read the page's.
fn lends_to_groups(doc: &laminapdf_model::Document, resources: &Dict) -> Result<bool> {
    let streams = |category: &str| -> Result<Vec<Dict>> {
        let Some(value) = resources.get(category) else {
            return Ok(Vec::new());
        };
        let Some(entries) = laminapdf_cos::tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (_, entry) in entries.iter() {
            let Some(object) = laminapdf_cos::tolerant(doc.cos().deref(entry))? else {
                continue;
            };
            match &*object {
                Object::Stream(s) => out.push(s.dict.clone()),
                Object::Dict(d) => {
                    // A graphics state: its soft mask's group.
                    let group = d
                        .get("SMask")
                        .map(|m| laminapdf_cos::tolerant(doc.cos().deref(m)))
                        .transpose()?
                        .flatten()
                        .and_then(|m| m.as_dict().and_then(|m| m.get("G").cloned()));
                    if let Some(group) = group
                        && let Some(Object::Stream(s)) = laminapdf_cos::tolerant(doc.cos().deref(&group))?.as_deref()
                    {
                        out.push(s.dict.clone());
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    };
    Ok(streams("Pattern")?
        .into_iter()
        .chain(streams("ExtGState")?)
        .any(|d| d.get("Resources").is_none()))
}

/// Removes what `marks` take from page `index`, lays out the lines they were on again and draws
/// the overlay. Returns the page and the objects it no longer draws.
fn redact_page(
    doc: &mut laminapdf_model::Document,
    index: usize,
    marks: &[Redact],
    language: Option<&str>,
    work: &Work,
) -> Result<PageDone> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let mut streams = contents_of(doc, index)?;
    let copied = copy_reached_forms(doc, index, marks, language, work, &mut streams)?;
    let (planned, cos_page, id) = {
        let pages = doc.pages()?;
        let page = pages.get(index).ok_or(incomplete("it is gone"))?;
        let read = read(doc, &page, index)?;
        work.spend(read.text.glyphs.len())?;
        let context = layers::Page {
            doc,
            resources: page.resources(),
        };
        let mut annotations = annotation_boxes(doc, &page)?;
        annotations.extend(copied.clips);
        let planned = plan(&context, read, marks, language, annotations, work, index)?;
        (planned, page.cos().clone(), page.id().clone())
    };
    let Planned { mut ir, removal, boxes } = planned;
    let refused = ir.remove_content(&removal);
    if !refused.is_empty() {
        return Err(incomplete("it shows text that can't be rewritten"));
    }
    let mut writer = PageContentWriter::new(doc.cos_mut().edit(), &cos_page)?;
    writer.write_parts(&ir, &ir.encode())?;
    if !boxes.is_empty() {
        writer
            .wrap_existing()
            .map_err(|_| incomplete("its content can't be closed for the overlay"))?;
        let font = if boxes.iter().any(|b| b.look.overlay_text.is_some()) {
            let helvetica: Dict = [
                ("Type", Object::name("Font")),
                ("Subtype", Object::name("Type1")),
                ("BaseFont", Object::name("Helvetica")),
                ("Encoding", Object::name("WinAnsiEncoding")),
            ]
            .into_iter()
            .collect();
            let font = writer.cos().create(Object::Dict(helvetica))?;
            Some(writer.add_font(font)?)
        } else {
            None
        };
        writer.append(&overlay(&boxes, font.as_ref()))?;
    }
    prune_resources(doc, index)?;
    streams.extend(contents_of(doc, index)?);
    let now = contents_of(doc, index)?;
    let mut originals = copied.originals;
    originals.extend(streams.difference(&now));
    Ok(PageDone { id, originals })
}

/// The rectangles of the page's annotations other than redaction marks and Popups, as four
/// corners in user space: a link or a note placed on the text after a removed stretch was placed
/// where that text was.
fn annotation_boxes(doc: &laminapdf_model::Document, page: &laminapdf_model::Page<'_>) -> Result<Vec<[V; 4]>> {
    Ok(doc
        .annotations(page)?
        .into_iter()
        .filter(|a| !matches!(a.subtype, AnnotSubtype::Redact | AnnotSubtype::Popup))
        .filter_map(|a| a.rect)
        .map(|r| [[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]])
        .collect())
}

/// A page's removal, planned: the IR to edit, what it removes, and the overlay's boxes.
struct Planned {
    ir: ContentOps,
    removal: Removal,
    boxes: Vec<OverlayBox>,
}

/// Plans page `index`'s removal (see [`redact_page`]).
fn plan(
    page: &layers::Page<'_>,
    read: Read,
    marks: &[Redact],
    language: Option<&str>,
    annotations: Vec<[V; 4]>,
    work: &Work,
    index: usize,
) -> Result<Planned> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let Read { ir, text, selector } = read;
    let areas: Vec<RedactArea> = marks.iter().map(|m| m.area.clone()).collect();
    let selection = selector.select(&areas, language);
    if selection.warnings.contains(&SelectionWarning::UnreadableText) {
        return Err(incomplete("it shows text that can't be read or placed"));
    }
    let quads = mark_quads(&selector, marks);
    // Copy on write along the draw path (plan §3.3) comes later: until then a form under a mark
    // is refused.
    for object in ir.objects() {
        work.spend(quads.len())?;
        if matches!(object.kind(), ContentObjectKind::Form | ContentObjectKind::XObject)
            && let Some(b) = object.bounds()
            && quads.iter().any(|m| overlaps(&rect_quad(relayout::rect(&b)), &m.quad))
        {
            return Err(incomplete("a mark reaches into a form"));
        }
    }
    let places = Places::new(&ir, &text);
    let taken: BTreeSet<usize> = selection.glyphs.iter().map(|g| g.index).collect();
    for &g in &taken {
        let place = places.of(g);
        if place.in_form {
            return Err(incomplete("a mark reaches into a form"));
        }
        if place.object.is_none() {
            return Err(incomplete("a mark takes text outside a text object"));
        }
    }
    text_marks_take_what_they_cover(&text, &quads, &taken, work, index)?;
    let operators: BTreeSet<usize> = taken.iter().filter_map(|&g| places.of(g).operator).collect();
    if page.named_text_around(&ir, &operators)? {
        return Err(incomplete(
            "a removed glyph is in marked content whose named property list holds its text",
        ));
    }
    if taken
        .iter()
        .any(|&g| text.glyphs.get(g).is_some_and(|t| t.ink.is_some()))
        && page.type3_procedures_show_text(&mut |n| work.spend(n))?
    {
        return Err(incomplete("a Type 3 font on it has a glyph procedure that shows text"));
    }
    let read = relayout::PageRead {
        ir: &ir,
        text: &text,
        selector: &selector,
        places: &places,
        taken: &taken,
    };
    let mut relayout = Relayout::new(read, annotations, work, index)?;
    relayout.run(marks, &quads)?;
    // White space between two removed stretches goes with them.
    let gone: BTreeSet<usize> = taken.union(&relayout.spaces).copied().collect();
    nothing_kept_from_the_pen(&ir, &places, &relayout, &gone, work, index)?;
    let Relayout {
        moved,
        splits,
        mut boxes,
        bands,
        ..
    } = relayout;
    boxes.extend(area_boxes(&selector, &quads, &bands, marks, &text, &taken));
    let removal = removal(&ir, &text, &places, &gone, &moved, &splits, index)?;
    Ok(Planned { ir, removal, boxes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_op_round_trips_through_json() {
        let op = ApplyRedactions::new(
            vec!["a7.0".parse().unwrap_or_else(|_| unreachable!())],
            vec!["John".to_owned()],
        );
        let json = serde_json::to_string(&op).unwrap_or_default();
        assert_eq!(json, r#"{"marks":["a7.0"],"terms":["John"]}"#);
        assert_eq!(serde_json::from_str::<ApplyRedactions>(&json).ok(), Some(op));
    }
}
