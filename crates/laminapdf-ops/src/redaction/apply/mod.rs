//! Applying redaction marks (E12 plan §2, §3), behind `cfg(laminapdf_unstable_redaction)` until
//! redaction is complete: the glyphs [`redaction_selection`](super::redaction_selection) takes go from the
//! page's own content, the rest of each line they were on is laid out again so no position
//! holds the removed width (§3.2), the overlay is drawn as a stream of its own (§3.7), and the
//! applied marks leave the file.
//!
//! What this part does not remove yet, and why the op stays gated: paths, shadings, patterns,
//! images and annotation appearances under a mark (plan §3.3 to §3.5), the text in other layers
//! (comments, fields, metadata, bookmarks, tags, fonts: §3.6, §4) and earlier revisions (§6).
//! It refuses (`redaction-incomplete`) what it can't remove safely: a mark reaching into
//! a Form XObject (copy on write, plan §3.3, comes later), text it can't read or place, text outside a text
//! object, clipping text, and content it can't parse.

mod layout;
mod overlay;

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{
    ContentObjectKind, ContentOps, ContentOwner, Operator, PageContentWriter, PlacedText, Removal, ShownGlyph, Tee,
};
use laminapdf_cos::{Dict, Object};
use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, PageId, PointPt};
use laminapdf_text::{TextExtractor, is_right_to_left};
use serde::{Deserialize, Serialize};

use super::geometry::{Quad, bounds, overlaps, rect_quad, subtract};
use super::{SelectionWarning, Selector, Shows};
use crate::annot::{Redact, RedactArea, every_annotation, object_dict, remove_annotations};
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::wire;
use layout::{Axes, Fate, LineGlyph, Segment, V, anchor, lay_out, segments};
use overlay::{OverlayBox, overlay};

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
        let mut by_page: BTreeMap<usize, Vec<Redact>> = BTreeMap::new();
        let mut applied: Vec<AnnotId> = Vec::new();
        for id in &self.marks {
            if applied.contains(id) {
                continue;
            }
            let (index, mark) = find_mark(doc, &all, id)?;
            by_page.entry(index).or_default().push(mark);
            applied.push(id.clone());
        }
        let language = super::language(doc)?;
        let work = Work::new();
        let mut pages = Vec::new();
        for (index, marks) in &by_page {
            pages.extend(redact_page(doc, *index, marks, language.as_deref(), &work)?);
        }
        let doomed = doomed_with_marks(&all, &applied);
        for page in remove_annotations(doc, &all, &doomed)? {
            if !pages.contains(&page) {
                pages.push(page);
            }
        }
        Ok(Effect {
            pages,
            removed: true,
            also_deleted: doomed.into_iter().filter(|id| !applied.contains(id)).collect(),
            ..Effect::default()
        })
    }
}

/// The page (by position) and keys of the mark `id`.
///
/// # Errors
/// `redaction-mark-missing` when no page lists it, it isn't a `Redact` annotation, or its keys
/// give no area.
fn find_mark(
    doc: &laminapdf_model::Document,
    all: &[(PageId, Vec<AnnotLink>)],
    id: &AnnotId,
) -> Result<(usize, Redact)> {
    let missing = || Error::RedactionMarkMissing(id.clone());
    let (index, link) = all
        .iter()
        .enumerate()
        .find_map(|(i, (_, annots))| annots.iter().find(|a| a.id == *id).map(|a| (i, a)))
        .ok_or_else(missing)?;
    if link.subtype != AnnotSubtype::Redact {
        return Err(missing());
    }
    let object = id.as_lamina_id().obj_ref().ok_or_else(missing)?;
    let dict: Dict = object_dict(doc, object)?.ok_or_else(missing)?;
    let mark = Redact::read(&dict).ok_or_else(missing)?;
    Ok((index, mark))
}

/// The applied marks with their Popups and the replies to them, followed to a fixed point;
/// never a mark that isn't applied.
fn doomed_with_marks(all: &[(PageId, Vec<AnnotLink>)], applied: &[AnnotId]) -> Vec<AnnotId> {
    let annots: Vec<&AnnotLink> = all.iter().flat_map(|(_, a)| a).collect();
    let mut doomed: Vec<AnnotId> = applied.to_vec();
    let mut set: BTreeSet<String> = applied.iter().map(ToString::to_string).collect();
    loop {
        let before = doomed.len();
        for annot in &annots {
            let follows = annot.in_reply_to.as_ref().is_some_and(|p| set.contains(&p.to_string()))
                || annot.parent.as_ref().is_some_and(|p| set.contains(&p.to_string()))
                || annots
                    .iter()
                    .any(|m| set.contains(&m.id.to_string()) && m.popup.as_ref() == Some(&annot.id));
            let other_mark = annot.subtype == AnnotSubtype::Redact;
            if follows && !other_mark && set.insert(annot.id.to_string()) {
                doomed.push(annot.id.clone());
            }
        }
        if doomed.len() == before {
            return doomed;
        }
    }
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

/// A mark's quads in page space, and whether it marks an area.
fn mark_quads(selector: &Selector, marks: &[Redact]) -> Vec<(Quad, bool, usize)> {
    marks
        .iter()
        .enumerate()
        .flat_map(|(m, mark)| {
            let is_area = matches!(mark.area, RedactArea::Area { .. });
            mark.area
                .quads()
                .into_iter()
                .map(move |q| (selector.page_quad(&crate::annot::geom::acrobat_order(q)), is_area, m))
        })
        .collect()
}

/// Where each glyph of the page is in the content: the text object of the page's own content
/// that shows it (by position in [`ContentOps::objects`]), and whether a form shows it.
struct Places {
    object: Vec<Option<usize>>,
    /// Each glyph's position among its text object's glyphs.
    position: Vec<usize>,
    operator: Vec<Option<usize>>,
    in_form: Vec<bool>,
}

impl Places {
    fn new(ir: &ContentOps, text: &laminapdf_text::PageText) -> Self {
        let mut owner = vec![None; ir.operators().len()];
        for (index, object) in ir.objects().iter().enumerate() {
            for slot in owner.get_mut(object.operators()).unwrap_or_default() {
                *slot = Some(index);
            }
        }
        let shows = ir.show_places();
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        let mut places = Self {
            object: Vec::with_capacity(text.glyphs.len()),
            position: Vec::with_capacity(text.glyphs.len()),
            operator: Vec::with_capacity(text.glyphs.len()),
            in_form: Vec::with_capacity(text.glyphs.len()),
        };
        for glyph in &text.glyphs {
            let place = usize::try_from(glyph.show).ok().and_then(|s| shows.get(s));
            let in_form = place.is_some_and(|p| p.in_form);
            let operator = place.and_then(|p| p.operator).filter(|_| !in_form);
            let object = operator
                .and_then(|op| owner.get(op).copied().flatten())
                .filter(|&o| ir.objects().get(o).is_some_and(|o| o.kind() == ContentObjectKind::Text));
            let count = object.map_or(0, |o| {
                let slot = counts.entry(o).or_insert(0);
                *slot += 1;
                *slot - 1
            });
            places.object.push(object);
            places.position.push(count);
            places.operator.push(operator);
            places.in_form.push(in_form);
        }
        places
    }
}

/// A text object being written again: its glyphs, as the IR takes them, and each one's
/// natural advance; `None` when its codes can't be read glyph by glyph, so all of it goes.
type Split = Option<(Vec<ShownGlyph>, Vec<[f64; 2]>)>;

/// Removes what `marks` take from page `index`, lays out the lines they were on again and draws
/// the overlay. Returns the page.
fn redact_page(
    doc: &mut laminapdf_model::Document,
    index: usize,
    marks: &[Redact],
    language: Option<&str>,
    work: &Work,
) -> Result<Option<PageId>> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let (planned, cos_page, id) = {
        let pages = doc.pages()?;
        let page = pages.get(index).ok_or(incomplete("it is gone"))?;
        let read = read(doc, &page, index)?;
        work.spend(read.text.glyphs.len())?;
        let planned = plan(read, marks, language, work, index)?;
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
    Ok(Some(id))
}

/// A page's removal, planned: the IR to edit, what it removes, and the overlay's boxes.
struct Planned {
    ir: ContentOps,
    removal: Removal,
    boxes: Vec<OverlayBox>,
}

/// Plans page `index`'s removal (see [`redact_page`]).
fn plan(read: Read, marks: &[Redact], language: Option<&str>, work: &Work, index: usize) -> Result<Planned> {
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
            && quads
                .iter()
                .any(|(q, _, _)| overlaps(&rect_quad([b.x0.get(), b.y0.get(), b.x1.get(), b.y1.get()]), q))
        {
            return Err(incomplete("a mark reaches into a form"));
        }
    }
    let places = Places::new(&ir, &text);
    let taken: BTreeSet<usize> = selection.glyphs.iter().map(|g| g.index).collect();
    for &g in &taken {
        if places.in_form.get(g).copied().unwrap_or(false) {
            return Err(incomplete("a mark reaches into a form"));
        }
        if places.object.get(g).copied().flatten().is_none() {
            return Err(incomplete("a mark takes text outside a text object"));
        }
    }
    let mut layout = Layout::new(&ir, &text, &selector, &places, &taken, work, index)?;
    layout.run(marks, &quads)?;
    let Layout {
        moved,
        splits,
        mut boxes,
        bands,
        ..
    } = layout;
    boxes.extend(area_boxes(&selector, &quads, &bands, marks, &text, &taken));
    let removal = removal(&ir, &text, &places, &taken, &moved, &splits, index)?;
    Ok(Planned { ir, removal, boxes })
}

/// What laying out a page's lines again found.
struct Layout<'a> {
    ir: &'a ContentOps,
    text: &'a laminapdf_text::PageText,
    selector: &'a Selector,
    places: &'a Places,
    taken: &'a BTreeSet<usize>,
    work: &'a Work,
    index: usize,
    /// The text objects of lines that lost glyphs, each split glyph by glyph.
    splits: BTreeMap<usize, Split>,
    /// The new origin of each glyph that moves.
    moved: BTreeMap<usize, V>,
    /// The overlay's boxes over the gaps.
    boxes: Vec<OverlayBox>,
    /// The bands across the page of the lines that lost glyphs, in page space, which area marks
    /// don't fill on their own.
    bands: Vec<[f64; 4]>,
    /// Each line's segments: its direction, and each segment's start and end on its baseline.
    neighbours: Vec<(V, V, V)>,
    /// The page's images, in page space.
    images: Vec<[f64; 4]>,
}

impl<'a> Layout<'a> {
    fn new(
        ir: &'a ContentOps,
        text: &'a laminapdf_text::PageText,
        selector: &'a Selector,
        places: &'a Places,
        taken: &'a BTreeSet<usize>,
        work: &'a Work,
        index: usize,
    ) -> Result<Self> {
        let images = ir
            .objects()
            .iter()
            .filter(|o| o.kind() == ContentObjectKind::Image)
            .filter_map(laminapdf_content::ContentObject::bounds)
            .map(|b| [b.x0.get(), b.y0.get(), b.x1.get(), b.y1.get()])
            .collect();
        let mut layout = Self {
            ir,
            text,
            selector,
            places,
            taken,
            work,
            index,
            splits: BTreeMap::new(),
            moved: BTreeMap::new(),
            boxes: Vec::new(),
            bands: Vec::new(),
            neighbours: Vec::new(),
            images,
        };
        layout.neighbours = layout.every_segment()?;
        Ok(layout)
    }

    fn incomplete(&self, reason: &'static str) -> Error {
        Error::RedactionIncomplete {
            page: self.index,
            reason,
        }
    }

    /// Every line's segments as they stand, for judging each other's alignment.
    fn every_segment(&self) -> Result<Vec<(V, V, V)>> {
        let mut out = Vec::new();
        for line in &self.selector.lines {
            self.work.spend(line.len())?;
            let glyphs: Vec<LineGlyph> = line.clone().filter_map(|g| self.glyph(g, Fate::Kept, 0.0)).collect();
            let Some(axes) = Axes::of(&glyphs) else { continue };
            for segment in segments(&axes, glyphs) {
                out.push((axes.along, axes.at(segment.start, 0.0), axes.at(segment.end, 0.0)));
            }
        }
        Ok(out)
    }

    /// The page's glyph `g` as the layout reads it.
    fn glyph(&self, g: usize, fate: Fate, natural: f64) -> Option<LineGlyph> {
        let glyph = self.text.glyphs.get(g)?;
        Some(LineGlyph {
            index: g,
            origin: [glyph.origin.x, glyph.origin.y],
            advance: [glyph.advance.0, glyph.advance.1],
            natural,
            size: glyph.size,
            space: !glyph.text.is_empty() && glyph.text.chars().all(char::is_whitespace),
            fate,
            visible: !glyph.invisible,
        })
    }

    /// The text object `object` split glyph by glyph, read once.
    fn split(&mut self, object: usize) -> Result<&Split> {
        if !self.splits.contains_key(&object) {
            let id = self
                .ir
                .objects()
                .get(object)
                .map(laminapdf_content::ContentObject::id)
                .ok_or_else(|| self.incomplete("its content changed while it was read"))?;
            if self.ir.removal_refusal(id).is_some() {
                return Err(self.incomplete("a mark takes text that clips what follows it"));
            }
            let members: Vec<usize> = (0..self.text.glyphs.len())
                .filter(|&g| self.places.object.get(g).copied().flatten() == Some(object))
                .collect();
            self.work.spend(members.len())?;
            let split = shown(&self.text.glyphs, &members)
                .and_then(|shown| self.ir.natural_advances(id, &shown).ok().map(|n| (shown, n)));
            self.splits.insert(object, split);
        }
        self.splits
            .get(&object)
            .ok_or_else(|| self.incomplete("its content changed while it was read"))
    }

    /// Lays out again every line that lost glyphs.
    fn run(&mut self, marks: &[Redact], quads: &[(Quad, bool, usize)]) -> Result<()> {
        let lines: Vec<std::ops::Range<usize>> = self
            .selector
            .lines
            .iter()
            .filter(|l| self.taken.range((*l).clone()).next().is_some())
            .cloned()
            .collect();
        for line in lines {
            self.work.spend(line.len())?;
            let mut glyphs = Vec::with_capacity(line.len());
            for g in line.clone() {
                glyphs.push(self.line_glyph(g)?);
            }
            let glyphs: Vec<LineGlyph> = glyphs.into_iter().flatten().collect();
            let axes = Axes::of(&glyphs).ok_or_else(|| self.incomplete("a line under a mark can't be measured"))?;
            for segment in segments(&axes, glyphs) {
                if segment.lost() {
                    self.segment(&axes, &segment, marks, quads)?;
                }
            }
        }
        Ok(())
    }

    /// Glyph `g` of a line that lost glyphs, with what happens to it.
    fn line_glyph(&mut self, g: usize) -> Result<Option<LineGlyph>> {
        let Some(glyph) = self.text.glyphs.get(g) else {
            return Ok(None);
        };
        let object = self.places.object.get(g).copied().flatten();
        let in_form = self.places.in_form.get(g).copied().unwrap_or(false);
        let (fate, natural) = match object {
            Some(object) => {
                let position = self.places.position.get(g).copied();
                let fate = if self.taken.contains(&g) {
                    Fate::Removed
                } else if glyph.invisible && self.over_image(g) {
                    Fate::Fixed
                } else {
                    Fate::Kept
                };
                match (self.split(object)?, position) {
                    (Some((_, natural)), Some(k)) => (fate, natural.get(k).copied().unwrap_or([0.0, 0.0])),
                    // A text object that can't be split goes whole.
                    _ => (Fate::Removed, [0.0, 0.0]),
                }
            }
            None if in_form => (Fate::Fixed, [0.0, 0.0]),
            None => return Err(self.incomplete("a line under a mark shows text outside a text object")),
        };
        let mut line_glyph = self.glyph(g, fate, 0.0);
        if let Some(lg) = &mut line_glyph {
            // The natural advance along the glyph's own advance.
            let direction = [glyph.advance.0, glyph.advance.1];
            let len = direction[0].hypot(direction[1]);
            lg.natural = if len > 1e-12 {
                (natural[0] * direction[0] + natural[1] * direction[1]) / len
            } else {
                natural[0].hypot(natural[1])
            };
        }
        Ok(line_glyph)
    }

    /// Whether glyph `g`'s middle lies on an image the page draws: invisible text over a scan.
    fn over_image(&self, g: usize) -> bool {
        let Some(glyph) = self.text.glyphs.get(g) else {
            return false;
        };
        let (sx, sy) = glyph
            .quad
            .iter()
            .fold((0.0, 0.0), |(x, y), p| (x + p.x.get() / 4.0, y + p.y.get() / 4.0));
        self.images
            .iter()
            .any(|[x0, y0, x1, y1]| (*x0..=*x1).contains(&sx) && (*y0..=*y1).contains(&sy))
    }

    /// Lays out one segment that lost glyphs, and boxes its gaps.
    fn segment(
        &mut self,
        axes: &Axes,
        segment: &Segment,
        marks: &[Redact],
        quads: &[(Quad, bool, usize)],
    ) -> Result<()> {
        // Invisible text over a scan keeps its place: its gap is under the image (§3.1).
        if segment
            .glyphs
            .iter()
            .all(|g| g.fate == Fate::Fixed || (g.fate == Fate::Removed && !g.visible))
        {
            return Ok(());
        }
        let em = segment.glyphs.iter().map(|g| g.size).fold(0.0_f64, f64::max);
        self.work.spend(self.neighbours.len())?;
        let near: Vec<(f64, f64)> = self
            .neighbours
            .iter()
            .filter(|(along, start, _)| {
                let across = axes.up_of(*start).abs();
                along[0] * axes.along[0] + along[1] * axes.along[1] > 0.99 && across > 0.3 * em && across <= 3.0 * em
            })
            .map(|(_, start, end)| (axes.along_of(*start), axes.along_of(*end)))
            .filter(|(s, e)| s.min(*e) < segment.end && s.max(*e) > segment.start)
            .collect();
        let right_to_left = segment.glyphs.iter().any(|g| {
            self.text
                .glyphs
                .get(g.index)
                .is_some_and(|t| t.text.chars().any(is_right_to_left))
        });
        let edge = anchor(segment.start, segment.end, right_to_left, &near);
        let laid = lay_out(axes, segment, edge);
        for (g, at) in laid.targets {
            self.moved.insert(g, at);
        }
        let mut band: Option<[f64; 4]> = None;
        for glyph in segment.glyphs.iter().filter(|g| g.fate == Fate::Removed) {
            if let Some(t) = self.text.glyphs.get(glyph.index) {
                let q = t.quad.map(|p| (p.x.get(), p.y.get()));
                let b = bounds(q.iter().copied()).unwrap_or([0.0; 4]);
                band = Some(band.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]));
            }
        }
        if let Some(b) = band {
            self.bands.push(b);
        }
        for gap in laid.gaps.iter().filter(|g| g.visible) {
            let Some(first) = self.text.glyphs.get(gap.first) else {
                continue;
            };
            let corners: Vec<V> = first
                .quad
                .iter()
                .map(|p| {
                    let u = self.selector.frame.to_user_space(PointPt::new(p.x, p.y));
                    [u.x, u.y]
                })
                .collect();
            let (lo, hi) = corners
                .iter()
                .map(|p| axes.up_of(*p))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
            if !lo.is_finite() || !hi.is_finite() {
                continue;
            }
            let page_quad = first.quad.map(|p| (p.x.get(), p.y.get()));
            let mark = quads
                .iter()
                .find(|(q, _, _)| overlaps(q, &page_quad))
                .map_or(0, |(_, _, m)| *m);
            let look = marks
                .get(mark)
                .or_else(|| marks.first())
                .map(|m| m.look.clone())
                .unwrap_or_default();
            self.boxes.push(OverlayBox {
                corners: [
                    axes.at(gap.from, lo),
                    axes.at(gap.to, lo),
                    axes.at(gap.to, hi),
                    axes.at(gap.from, hi),
                ],
                look,
            });
        }
        Ok(())
    }
}

/// The boxes the marks keep on their own: the parts of area marks outside the bands of the
/// lines that lost text (a band reaches across the page, so a box edge never falls where the
/// removed text ended), and the quads of a text mark that took no visible text.
fn area_boxes(
    selector: &Selector,
    quads: &[(Quad, bool, usize)],
    bands: &[[f64; 4]],
    marks: &[Redact],
    text: &laminapdf_text::PageText,
    taken: &BTreeSet<usize>,
) -> Vec<OverlayBox> {
    let far = super::MARK_REACH;
    let holes: Vec<[f64; 4]> = bands
        .iter()
        .map(|[x0, y0, x1, y1]| {
            // A band across a horizontal line spans the page's width; across a vertical one,
            // its height; a turned line's band is the whole page.
            if (x1 - x0) >= (y1 - y0) {
                [-far, *y0, far, *y1]
            } else {
                [*x0, -far, *x1, far]
            }
        })
        .collect();
    let to_user = |(x, y): (f64, f64)| {
        let u = selector.frame.to_user_space(PointPt::from_points(x, y));
        [u.x, u.y]
    };
    let mut out = Vec::new();
    for (quad, is_area, m) in quads {
        let Some(mark) = marks.get(*m) else { continue };
        if *is_area {
            for [x0, y0, x1, y1] in subtract(super::select::box_of(quad), &holes) {
                out.push(OverlayBox {
                    corners: [
                        to_user((x0, y1)),
                        to_user((x1, y1)),
                        to_user((x1, y0)),
                        to_user((x0, y0)),
                    ],
                    look: mark.look.clone(),
                });
            }
        } else {
            let took_visible = taken.iter().any(|&g| {
                text.glyphs
                    .get(g)
                    .is_some_and(|t| !t.invisible && overlaps(&t.quad.map(|p| (p.x.get(), p.y.get())), quad))
            });
            if !took_visible {
                out.push(OverlayBox {
                    corners: quad.map(to_user),
                    look: mark.look.clone(),
                });
            }
        }
    }
    out
}

/// The glyphs `members` (a text object's, in order) as the content IR rewrites them, straight
/// from what the extractor read: each code with its width, and whether word spacing applies to
/// it (the single-byte code 32, §9.3.3). `None` for vertical text, which isn't laid out on a
/// line.
fn shown(glyphs: &[laminapdf_text::Glyph], members: &[usize]) -> Option<Vec<ShownGlyph>> {
    members
        .iter()
        .map(|&g| {
            let glyph = glyphs.get(g).filter(|glyph| !glyph.vertical)?;
            let code = glyph.code;
            Some(ShownGlyph::new(
                code.value,
                code.len,
                glyph.width,
                code.len == 1 && code.value == 32,
            ))
        })
        .collect()
}

/// What the page's content loses: every taken glyph, the lines laid out again, the replacement
/// text of the marked content holding a removed glyph, and the operators the syntax doesn't
/// know.
fn removal(
    ir: &ContentOps,
    text: &laminapdf_text::PageText,
    places: &Places,
    taken: &BTreeSet<usize>,
    moved: &BTreeMap<usize, V>,
    splits: &BTreeMap<usize, Split>,
    index: usize,
) -> Result<Removal> {
    let incomplete = |reason| Error::RedactionIncomplete { page: index, reason };
    let mut removal = Removal::new();
    // Operators the syntax doesn't know: outside every object they go; inside a text object,
    // the object is written again without them.
    let mut owner = vec![None; ir.operators().len()];
    for (k, object) in ir.objects().iter().enumerate() {
        for slot in owner.get_mut(object.operators()).unwrap_or_default() {
            *slot = Some(k);
        }
    }
    let mut rewritten: BTreeSet<usize> = splits.keys().copied().collect();
    for (i, op) in ir.operators().iter().enumerate() {
        if matches!(op.operator(), Operator::Unknown(_)) {
            match owner.get(i).copied().flatten() {
                Some(k) if ir.objects().get(k).is_some_and(|o| o.kind() == ContentObjectKind::Text) => {
                    rewritten.insert(k);
                }
                Some(_) => return Err(incomplete("it holds operators no reader knows inside a drawing")),
                None => {
                    removal.operators.insert(i);
                }
            }
        }
    }
    let mut gone_operators: BTreeSet<usize> = BTreeSet::new();
    for k in rewritten {
        let Some(object) = ir.objects().get(k) else { continue };
        let members: Vec<usize> = (0..text.glyphs.len())
            .filter(|&g| places.object.get(g).copied().flatten() == Some(k))
            .collect();
        let shown = match splits.get(&k) {
            Some(Some((shown, _))) => Some(shown.clone()),
            Some(None) => None,
            None => {
                let shown = shown(&text.glyphs, &members);
                if shown.is_none() {
                    return Err(incomplete(
                        "it holds operators no reader knows in text it can't rewrite",
                    ));
                }
                shown
            }
        };
        let rewrite = if let Some(shown) = shown {
            let targets = members
                .iter()
                .map(|&g| {
                    if taken.contains(&g) {
                        gone_operators.extend(places.operator.get(g).copied().flatten());
                        None
                    } else if let Some(at) = moved.get(&g) {
                        Some(*at)
                    } else {
                        text.glyphs.get(g).map(|t| [t.origin.x, t.origin.y])
                    }
                })
                .collect();
            PlacedText::new(shown, targets)
        } else {
            gone_operators.extend(
                members
                    .iter()
                    .filter_map(|&g| places.operator.get(g).copied().flatten()),
            );
            PlacedText::emptied()
        };
        removal.placed.insert(object.id(), rewrite);
    }
    // The replacement text of marked content that held a removed glyph could carry it.
    for (k, seq) in ir.marked().iter().enumerate() {
        let end = seq.end.unwrap_or(usize::MAX);
        if gone_operators.range(seq.begin..=end).next().is_some() {
            removal.cleared.insert(k);
        }
    }
    Ok(removal)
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
