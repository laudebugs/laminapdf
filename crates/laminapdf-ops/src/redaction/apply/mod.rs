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
mod marks;
mod pruning;
mod written;

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, ContentOwner, PageContentWriter, Removal, Tee};
use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, PageId};
use laminapdf_text::TextExtractor;
use serde::{Deserialize, Serialize};

use super::geometry::{Quad, convex, flat, overlaps, rect_quad, strictly_inside};
use super::relay::{self, OverlayBox, PageRead, Places, V, Work, overlay};
use super::{SelectionWarning, Selector, Shows};
use crate::annot::{Redact, RedactArea, every_annotation, object_dict, remove_annotations};
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::wire;
use written::area_boxes;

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

/// A page applying has finished: its ID, and the objects it no longer draws that it drew
/// before or along the way (content streams, copied forms).
struct PageDone {
    id: PageId,
    originals: BTreeSet<u32>,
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
    let mut streams = pruning::contents_of(doc, index)?;
    let copied = copies::copy_reached(doc, index, marks, language, work, &mut streams)?;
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
    pruning::prune_resources(doc, index)?;
    let now = pruning::contents_of(doc, index)?;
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
            && quads.iter().any(|m| overlaps(&rect_quad(relay::rect(&b)), &m.quad))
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
    // Only the fonts of removed glyphs: a Type 3 font the marks leave alone keeps its
    // procedures as they were.
    let removes_from = |font: Option<ObjRef>| {
        taken
            .iter()
            .any(|&g| text.glyphs.get(g).is_some_and(|t| t.font == font))
    };
    if page.type3_procedures_show_text(&removes_from, &mut |n| work.spend(n))? {
        return Err(incomplete("a Type 3 font on it has a glyph procedure that shows text"));
    }
    let read = PageRead {
        ir: &ir,
        text: &text,
        frame: &selector.frame,
        places: &places,
        taken: &taken,
        skipped: &BTreeSet::new(),
    };
    let look = |g: usize| relay::BoxLook {
        mark: look_of(&text, g, marks, &quads),
        colour: None,
    };
    let relay::Relaid {
        removal,
        mut boxes,
        bands,
    } = relay::relay(read, annotations, &look, work, index)?;
    boxes.extend(area_boxes(&selector, &quads, &bands, marks, &text, &taken));
    Ok(Planned { ir, removal, boxes })
}

/// The look of the mark that took glyph `g` of `text`: the first whose quads meet it, else the
/// page's first mark's.
fn look_of(
    text: &laminapdf_text::PageText,
    g: usize,
    marks: &[Redact],
    quads: &[MarkQuad],
) -> crate::annot::RedactLook {
    let page_quad = text.glyphs.get(g).map(|t| t.quad.map(|p| (p.x.get(), p.y.get())));
    let mark = page_quad
        .and_then(|q| quads.iter().find(|m| overlaps(&m.quad, &q)))
        .map_or(0, |m| m.mark);
    marks
        .get(mark)
        .or_else(|| marks.first())
        .map(|m| m.look.clone())
        .unwrap_or_default()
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
