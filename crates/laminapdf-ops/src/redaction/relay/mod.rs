//! Laying a page's lines out again once some of their glyphs go (E12 plan §3.2): what applying
//! redactions and the hidden-content strip's covered text (E12q) share. Each removed stretch
//! becomes a 2 em gap, the rest of its line moves with nothing taken from the removed text, and
//! the page's content is written again to match; what can't move safely refuses with
//! `redaction-incomplete`, which the strip takes as its cue to keep the exact gap instead.

mod layout;
pub(crate) mod lines;
mod overlay;
mod relayout;
mod rewrite;

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_content::{ContentObjectKind, ContentOps, Removal, ShownGlyph};
use laminapdf_model::PageFrame;

use crate::annot::RedactLook;
use crate::error::{Error, Result};
pub(crate) use layout::V;
pub(crate) use overlay::{OverlayBox, overlay};
use relayout::Relayout;
#[cfg(laminapdf_unstable_redaction)]
pub(crate) use relayout::rect;

/// A page as laying it out again reads it: its IR (recorded), its text, where each glyph is in
/// the content, the glyphs that go, and the objects that don't count as drawings on a line
/// (covers the strip replaces).
#[derive(Clone, Copy)]
pub(crate) struct PageRead<'a> {
    pub(crate) ir: &'a ContentOps,
    pub(crate) text: &'a laminapdf_text::PageText,
    pub(crate) frame: &'a PageFrame,
    pub(crate) places: &'a Places,
    pub(crate) taken: &'a BTreeSet<usize>,
    pub(crate) skipped: &'a BTreeSet<usize>,
}

/// A page laid out again: what its content loses, the boxes over its gaps, and the bands across
/// the page of the lines that lost glyphs (page space).
pub(crate) struct Relaid {
    pub(crate) removal: Removal,
    pub(crate) boxes: Vec<OverlayBox>,
    #[cfg_attr(
        not(laminapdf_unstable_redaction),
        expect(dead_code, reason = "applying redactions reads it")
    )]
    pub(crate) bands: Vec<[f64; 4]>,
}

/// Lays out again every line of `read` that loses a glyph of `read.taken`. `annotations` are
/// rectangles (user space) that can't move with a line; `look` gives the look of the box over
/// the gap whose first glyph is the one given. Page `index` names the page in a refusal.
///
/// # Errors
/// [`Error::RedactionIncomplete`] for a page that can't be laid out again safely (see the E12
/// plan's refusals), `limit-exceeded` when `work` runs out, and the document's own errors.
pub(crate) fn relay(
    read: PageRead<'_>,
    annotations: Vec<[V; 4]>,
    look: &dyn Fn(usize) -> RedactLook,
    work: &Work,
    index: usize,
) -> Result<Relaid> {
    let mut relayout = Relayout::new(read, annotations, work, index)?;
    relayout.run(look)?;
    // White space between two removed stretches goes with them.
    let gone: BTreeSet<usize> = read.taken.union(&relayout.spaces).copied().collect();
    nothing_kept_from_the_pen(read.ir, read.places, &relayout, &gone, work, index)?;
    let removal = rewrite::removal(
        read.ir,
        read.text,
        read.places,
        &gone,
        &relayout.moved,
        &relayout.splits,
        index,
    )?;
    Ok(Relaid {
        removal,
        boxes: relayout.boxes,
        bands: relayout.bands,
    })
}

/// The rectangles of the page's annotations other than redaction marks and Popups, as four
/// corners in user space, which can't move with a line: a link or a note placed on the text after a removed stretch was placed
/// where that text was.
pub(crate) fn annotation_boxes(
    doc: &laminapdf_model::Document,
    page: &laminapdf_model::Page<'_>,
) -> Result<Vec<[V; 4]>> {
    Ok(doc
        .annotations(page)?
        .into_iter()
        .filter(|a| {
            !matches!(
                a.subtype,
                laminapdf_model::AnnotSubtype::Redact | laminapdf_model::AnnotSubtype::Popup
            )
        })
        .filter_map(|a| a.rect)
        .map(|r| [[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]])
        .collect())
}

/// The work one apply or strip may do: every glyph read, every line laid out and every neighbour
/// compared costs a step, so a page built to make the layout quadratic ends with
/// `limit-exceeded` instead of running on.
pub(crate) struct Work {
    left: std::cell::Cell<usize>,
}

/// How many steps [`Work`] allows: far past a long document's text.
#[cfg_attr(
    not(laminapdf_unstable_redaction),
    expect(dead_code, reason = "applying redactions spends it")
)]
const WORK_LIMIT: usize = 50_000_000;

impl Work {
    #[cfg_attr(
        not(laminapdf_unstable_redaction),
        expect(dead_code, reason = "applying redactions spends it")
    )]
    pub(crate) const fn new() -> Self {
        Self {
            left: std::cell::Cell::new(WORK_LIMIT),
        }
    }

    /// A budget of `steps` instead: the strip lends the layout what its own budget has left.
    pub(crate) const fn limited(steps: usize) -> Self {
        Self {
            left: std::cell::Cell::new(steps),
        }
    }

    /// The steps left.
    pub(crate) fn left(&self) -> usize {
        self.left.get()
    }

    pub(crate) fn spend(&self, steps: usize) -> Result<()> {
        let left = self.left.get().checked_sub(steps);
        self.left.set(left.unwrap_or(0));
        left.map(|_| ()).ok_or(Error::Cos(laminapdf_cos::Error::LimitExceeded {
            limit: laminapdf_cos::Limit::ContentOperators,
            at: None,
        }))
    }
}

/// Where a glyph of the page is in the content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Place {
    /// The text object of the page's own content that shows it, by position in
    /// [`ContentOps::objects`]; `None` for a glyph a form shows or one outside every text object.
    pub(crate) object: Option<usize>,
    /// Its position among that text object's glyphs.
    pub(crate) position: usize,
    /// The operator of the page's content that shows it; `None` when a form shows it.
    pub(crate) operator: Option<usize>,
    /// A form shows it.
    pub(crate) in_form: bool,
}

/// Where each glyph of the page is in the content, and each text object's glyphs.
pub(crate) struct Places {
    glyphs: Vec<Place>,
    /// Each text object's glyphs, in order.
    members: BTreeMap<usize, Vec<usize>>,
}

impl Places {
    pub(crate) fn new(ir: &ContentOps, text: &laminapdf_text::PageText) -> Self {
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
    pub(crate) fn of(&self, g: usize) -> Place {
        self.glyphs.get(g).copied().unwrap_or_default()
    }

    /// The glyphs of text object `object`, in order.
    pub(crate) fn members(&self, object: usize) -> &[usize] {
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

/// A text object being written again: its glyphs, as the IR takes them, and each one's
/// natural advance; `None` when its codes can't be read glyph by glyph, so all of it goes.
pub(crate) type Split = Option<(Vec<ShownGlyph>, Vec<[f64; 2]>)>;
