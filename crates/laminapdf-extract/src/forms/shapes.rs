//! The places a page draws to write in: closed boxes (from stroked rectangles and from ruling
//! lines that meet), shaded boxes, rows of touching cells, ruling lines on their own, and
//! runs of underscores or dots.

use laminapdf_syntax::CancelToken;

use super::geom::{R, TOL, near};
use super::text::{Chunk, ChunkKind, band};
use super::{MAX_CANDIDATES, MAX_RULES, SuggestionReason};
use crate::tables::{Edges, Rule};

/// Steps the box search may take on one page (pairs of rules and rules met), so a page of
/// thousands of lines costs a bounded time.
const WORK: usize = 8_000_000;
/// The smallest side of a box worth a field (points).
const MIN_SIDE: f64 = 5.0;
/// The largest side of a check box (points).
const MAX_CHECK: f64 = 26.0;
/// How wide a ruling line must be to be an underline (points).
const MIN_UNDERLINE: f64 = 28.0;
/// The most characters a cell's caption has.
const MAX_CAPTION_CHARS: usize = 60;
/// The largest text that captions a cell (points).
const CAPTION_SIZE: f64 = 9.5;
/// The height a field on an underline gets (points).
const UNDERLINE_HEIGHT: f64 = 14.0;

/// What one page's search may still spend, and the token that stops it: every loop that grows
/// with the rules, boxes or text charges here, so a page of thousands of lines costs a bounded,
/// repeatable amount of work however it is drawn.
pub(crate) struct Work<'c> {
    left: usize,
    cancel: &'c CancelToken,
}

impl<'c> Work<'c> {
    pub(crate) fn new(cancel: &'c CancelToken) -> Self {
        Self { left: WORK, cancel }
    }

    /// Charges `steps`.
    pub(crate) fn charge(&mut self, steps: usize) {
        self.left = self.left.saturating_sub(steps);
    }

    /// Whether the search may go on: budget left and not cancelled.
    pub(crate) fn ok(&self) -> bool {
        self.left > 0 && !self.cancel.is_cancelled()
    }
}

/// The narrowest cell of a band that holds a field (points).
const MIN_CELL: f64 = 40.0;
/// The shortest rule that can open a band (points).
const MIN_BAND_RULE: f64 = 60.0;
/// Where a cell's text must end for the cell to count as holding only a caption: a share of its height.
const CAPTION_DEPTH: f64 = 0.6;
/// The tallest box that is a comb cell, and the shortest (points).
const COMB_HEIGHT: std::ops::RangeInclusive<f64> = 8.0..=40.0;
/// The widest gap between the cells of a comb (points).
const COMB_GAP: f64 = 3.0;
/// The most of the page a box may cover, and the widest, as shares of the page.
const MAX_BOX_AREA: f64 = 0.35;
const MAX_BOX_WIDTH: f64 = 0.97;
/// The longest an underline may be, as a share of the page's width: longer rules divide sections.
const MAX_UNDERLINE: f64 = 0.65;
/// A shaded box's height (points) and least width.
const SHADED_HEIGHT: std::ops::RangeInclusive<f64> = 9.0..=150.0;
const SHADED_WIDTH: f64 = 30.0;

/// How far outside the page a box may reach and still count (points): printers' bleed.
const PAGE_MARGIN: f64 = 5.0;
/// The least size of a field's box (points): a box of at least this width and height is a text field.
const MIN_FIELD: (f64, f64) = (20.0, 8.0);
/// The most text chunks a caption cell holds: more is a table's own text.
const MAX_CAPTION_CHUNKS: usize = 4;
/// How far in from a cell's left edge its caption may start (points).
const CAPTION_INSET: f64 = 14.0;
/// The shortest and the least share of a cell that may be left under its caption: smaller is no field.
const MIN_REST: f64 = 8.0;
const MIN_REST_SHARE: f64 = 0.3;
/// How close to a band's side a divider must be, to cut the band (points), and how much of the
/// band's height it must cross (a share).
const DIVIDER_INSET: f64 = 8.0;
const DIVIDER_CROSS: f64 = 0.3;
/// The shortest heading text (characters): a "$" at a rule's start is a currency sign, not a heading.
const MIN_HEADING: usize = 4;
/// How far a heading's start may be from its rule's start (points).
const HEADING_INSET: f64 = 8.0;

/// A place that may take a field.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) rect: R,
    pub(crate) reason: SuggestionReason,
    /// The caption inside the cell, for a captioned cell.
    pub(crate) caption: Option<String>,
    /// Whether a label must be found for it to stay (a bare line is decoration).
    pub(crate) needs_label: bool,
}

impl Candidate {
    fn new(rect: R, reason: SuggestionReason) -> Self {
        Self {
            rect,
            reason,
            caption: None,
            needs_label: false,
        }
    }

    /// Which wins where two overlap: lower first.
    pub(crate) fn rank(&self) -> u8 {
        match self.reason {
            SuggestionReason::ClosedBox | SuggestionReason::CaptionedCell | SuggestionReason::SmallSquare => 0,
            SuggestionReason::Comb => 1,
            SuggestionReason::Underline => 2,
            SuggestionReason::Underscores => 3,
            SuggestionReason::Dots => 4,
            SuggestionReason::ShadedBox => 5,
        }
    }
}

/// Every place on the page `edges` and `chunks` describe, in a fixed order.
pub(crate) fn candidates(edges: Option<&Edges>, chunks: &[Chunk], page: R, cancel: &CancelToken) -> Vec<Candidate> {
    let mut out = Vec::new();
    let Some(edges) = edges else {
        blanks(chunks, &mut out);
        return out;
    };
    let mut work = Work::new(cancel);
    let boxes = closed_boxes(edges, page, &mut work);
    let (combs, singles) = combs(&boxes, &mut work);
    out.extend(combs.into_iter().map(|r| Candidate::new(r, SuggestionReason::Comb)));
    for b in &singles {
        out.extend(from_box(b, chunks));
    }
    for f in edges.fills.iter().map(R::from_rect).filter(|f| plausible(f, page)) {
        let (small, wide) = (is_square(&f), SHADED_HEIGHT.contains(&f.h()) && f.w() >= SHADED_WIDTH);
        if (small || wide) && contents(&f, chunks).is_empty() {
            let reason = if small {
                SuggestionReason::SmallSquare
            } else {
                SuggestionReason::ShadedBox
            };
            out.push(Candidate::new(f, reason));
        }
    }
    bands(edges, &boxes, chunks, page, &mut work, &mut out);
    underlines(edges, &boxes, chunks, page, &mut work, &mut out);
    blanks(chunks, &mut out);
    out.truncate(MAX_CANDIDATES);
    out
}

fn valid(r: &Rule) -> bool {
    r.at.is_finite() && r.from.is_finite() && r.to.is_finite() && r.to - r.from >= MIN_SIDE
}

/// The closed boxes: stroked rectangles, and the cells that ruling lines make where they meet.
///
/// `tables/lattice.rs` also finds cells from rules, but only to build a whole table (a complete
/// grid, snapped to shared coordinates, with text counted in each cell). A form's boxes stand
/// alone, may sit in no grid and are wanted empty, so this pairs vertical rules with the
/// horizontal rules that join them instead, within the work budget.
fn closed_boxes(edges: &Edges, page: R, work: &mut Work<'_>) -> Vec<R> {
    let mut found: Vec<R> = edges.boxes.iter().map(R::from_rect).collect();
    found.extend(rule_boxes(edges, page.w(), work));
    found.retain(|b| plausible(b, page));
    found.sort_by(|a, b| {
        a.y0.total_cmp(&b.y0)
            .then(a.x0.total_cmp(&b.x0))
            .then(a.area().total_cmp(&b.area()))
    });
    let mut out: Vec<R> = Vec::new();
    for b in found {
        if out.len() >= MAX_CANDIDATES {
            break;
        }
        // Boxes are sorted by top edge, so a repeat is among the last few with that edge.
        let repeat = out
            .iter()
            .rev()
            .take_while(|o| b.y0 - o.y0 <= TOL)
            .any(|o| o.iou(&b) > 0.9);
        if !repeat {
            out.push(b);
        }
    }
    out
}

fn plausible(b: &R, page: R) -> bool {
    b.finite()
        && b.w() >= MIN_SIDE
        && b.h() >= MIN_SIDE
        && b.x0 >= page.x0 - PAGE_MARGIN
        && b.y0 >= page.y0 - PAGE_MARGIN
        && b.x1 <= page.x1 + PAGE_MARGIN
        && b.y1 <= page.y1 + PAGE_MARGIN
        && b.area() <= MAX_BOX_AREA * page.area()
        && b.w() <= MAX_BOX_WIDTH * page.w()
}

/// Boxes between pairs of vertical rules: for each vertical rule, the next ones to its right
/// that share some of its height, and the horizontal rules that join them, two at a time.
fn rule_boxes(edges: &Edges, page_width: f64, work: &mut Work<'_>) -> Vec<R> {
    let mut h: Vec<Rule> = edges.horizontal.iter().copied().filter(valid).take(MAX_RULES).collect();
    let mut v: Vec<Rule> = edges.vertical.iter().copied().filter(valid).take(MAX_RULES).collect();
    h.sort_by(|a, b| a.at.total_cmp(&b.at));
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out = Vec::new();
    for (i, left) in v.iter().enumerate() {
        let mut taken: Vec<(f64, f64)> = Vec::new();
        let mut covered = 0.0;
        for right in v.iter().skip(i + 1) {
            work.charge(1);
            if !work.ok() || right.at - left.at > MAX_BOX_WIDTH * page_width {
                break;
            }
            if right.at - left.at < MIN_SIDE {
                continue;
            }
            let (lo, hi) = (left.from.max(right.from), left.to.min(right.to));
            if hi - lo < MIN_SIDE {
                continue;
            }
            let ys = joining(&h, left.at, right.at, lo, hi, work);
            work.charge(taken.len() + ys.len());
            for pair in ys.windows(2) {
                let &[a, b] = pair else { continue };
                let seen = taken.iter().any(|&(t0, t1)| (b.min(t1) - a.max(t0)) > 0.5 * (b - a));
                if b - a >= MIN_SIDE && !seen {
                    taken.push((a, b));
                    covered += b - a;
                    out.push(R::new(left.at, a, right.at, b));
                }
            }
            if covered >= left.to - left.from - 2.0 * TOL || out.len() >= 4 * MAX_CANDIDATES {
                break;
            }
        }
        if !work.ok() {
            break;
        }
    }
    out
}

/// The y of the horizontal rules in `h` (sorted by y) that run from `x0` to `x1` and lie
/// between `lo` and `hi`, nearby ones counted once.
fn joining(h: &[Rule], x0: f64, x1: f64, lo: f64, hi: f64, work: &mut Work<'_>) -> Vec<f64> {
    let start = h.partition_point(|r| r.at < lo - TOL);
    let mut ys: Vec<f64> = Vec::new();
    for r in h.iter().skip(start).take_while(|r| r.at <= hi + TOL) {
        work.charge(1);
        if !work.ok() {
            break;
        }
        if r.from <= x0 + TOL && r.to >= x1 - TOL && ys.last().is_none_or(|&last| r.at - last > TOL) {
            ys.push(r.at);
        }
    }
    ys
}

/// Rows of two or more cells of one size that touch, as one box each; and the boxes that are
/// left. A box that holds another is a frame or a table's outline, and is left out.
fn combs(boxes: &[R], work: &mut Work<'_>) -> (Vec<R>, Vec<R>) {
    // Each box is compared with every other: charged up front, and skipped when it would not fit.
    let pairs = boxes.len().saturating_mul(boxes.len());
    work.charge(pairs);
    let framed: Vec<bool> = if work.ok() {
        boxes
            .iter()
            .map(|b| boxes.iter().any(|o| o != b && b.area() > 1.15 * o.area() && b.holds(o)))
            .collect()
    } else {
        vec![false; boxes.len()]
    };
    let mut cells: Vec<R> = boxes
        .iter()
        .zip(&framed)
        .filter(|&(b, &framed)| !framed && COMB_HEIGHT.contains(&b.h()) && (6.0..=MAX_CHECK).contains(&b.w()))
        .map(|(b, _)| *b)
        .collect();
    cells.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
    let mut combs = Vec::new();
    let mut used: Vec<R> = Vec::new();
    let mut run: Vec<R> = Vec::new();
    for cell in cells {
        let joins = run.last().is_some_and(|last| {
            near(last.y0, cell.y0)
                && near(last.y1, cell.y1)
                && near(last.w(), cell.w())
                && (-TOL..=COMB_GAP).contains(&(cell.x0 - last.x1))
        });
        if !joins {
            end_run(&mut run, &mut combs, &mut used);
        }
        run.push(cell);
    }
    end_run(&mut run, &mut combs, &mut used);
    let singles = boxes
        .iter()
        .zip(&framed)
        .filter(|&(b, &framed)| !framed && !used.contains(b))
        .map(|(b, _)| *b)
        .collect();
    (combs, singles)
}

fn end_run(run: &mut Vec<R>, combs: &mut Vec<R>, used: &mut Vec<R>) {
    if run.len() >= 2 {
        if let Some(first) = run.first().copied() {
            combs.push(run.iter().fold(first, |a, b| a.union(b)));
        }
        used.append(run);
    }
    run.clear();
}

/// The text chunks whose centres lie inside `b`.
fn contents<'c>(b: &R, chunks: &'c [Chunk]) -> Vec<&'c Chunk> {
    band(chunks, b.y0, b.y1)
        .iter()
        .filter(|c| c.kind == ChunkKind::Text && c.bounds.cx() >= b.x0 && c.bounds.cx() <= b.x1)
        .collect()
}

/// Whether `b` is a small square: a check box's shape.
fn is_square(b: &R) -> bool {
    b.w() <= MAX_CHECK && b.h() <= MAX_CHECK && b.w().max(b.h()) <= 1.4 * b.w().min(b.h())
}

/// What a single box asks for: a check box when it is a small empty square, a field when it
/// is empty, the part below its caption when it holds only a caption at the top.
fn from_box(b: &R, chunks: &[Chunk]) -> Option<Candidate> {
    let inside = contents(b, chunks);
    let square = is_square(b);
    if inside.is_empty() {
        return if square {
            Some(Candidate::new(*b, SuggestionReason::SmallSquare))
        } else if b.w() >= MIN_FIELD.0 && b.h() >= MIN_FIELD.1 {
            Some(Candidate::new(*b, SuggestionReason::ClosedBox))
        } else {
            None
        };
    }
    let bottom = inside.iter().map(|c| c.bounds.y1).fold(f64::NEG_INFINITY, f64::max);
    // A caption is small print over the blank; larger text is a table's own.
    if square
        || bottom > b.y0 + CAPTION_DEPTH * b.h()
        || inside.len() > MAX_CAPTION_CHUNKS
        || inside.iter().any(|c| c.size > CAPTION_SIZE)
    {
        return None;
    }
    // One short line at the cell's left edge.
    let top = inside.iter().map(|c| c.bounds.cy()).fold(f64::INFINITY, f64::min);
    let one_line = inside.iter().all(|c| c.bounds.cy() - top <= 3.0);
    let left = inside.iter().map(|c| c.bounds.x0).fold(f64::INFINITY, f64::min);
    let chars: usize = inside.iter().map(|c| c.text.chars().count()).sum();
    if !one_line || left - b.x0 > CAPTION_INSET || chars > MAX_CAPTION_CHARS {
        return None;
    }
    let rest = R::new(b.x0, bottom + 0.5, b.x1, b.y1);
    if rest.h() < MIN_REST || rest.h() < MIN_REST_SHARE * b.h() {
        return None;
    }
    let mut lines: Vec<&Chunk> = inside;
    lines.sort_by(|a, b| {
        a.bounds
            .cy()
            .total_cmp(&b.bounds.cy())
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let caption = lines.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    let mut found = Candidate::new(rest, SuggestionReason::CaptionedCell);
    found.caption = Some(caption);
    Some(found)
}

/// How far apart the rules of a band may be (points).
const BAND: std::ops::RangeInclusive<f64> = 20.0..=90.0;

/// Open bands: two ruling lines one over the other with only a caption in the top of the space
/// between them (and perhaps dividers), which is how many printed forms mark a field with no
/// box around it. The field is what lies under the caption. A band is cut at the dividers that
/// cross it.
fn bands(edges: &Edges, boxes: &[R], chunks: &[Chunk], page: R, work: &mut Work<'_>, out: &mut Vec<Candidate>) {
    let mut h: Vec<Rule> = edges.horizontal.iter().copied().filter(valid).take(MAX_RULES).collect();
    h.sort_by(|a, b| a.at.total_cmp(&b.at));
    let v: Vec<&Rule> = edges.vertical.iter().filter(|v| valid(v)).take(MAX_RULES).collect();
    for (i, top) in h.iter().enumerate() {
        if !work.ok() {
            return;
        }
        if top.to - top.from < MIN_BAND_RULE || out.len() >= MAX_CANDIDATES {
            continue;
        }
        let Some(next) = h
            .iter()
            .skip(i + 1)
            .take_while(|b| b.at - top.at <= *BAND.end())
            .inspect(|_| work.charge(1))
            .find(|b| shared(top, b) >= 0.8 * (top.to - top.from).min(b.to - b.from))
        else {
            continue;
        };
        // The nearest rule under this one closes the band; one too close is no band.
        let bottom_at = next.at;
        if bottom_at - top.at < *BAND.start() {
            continue;
        }
        work.charge(h.len());
        for bottom in h.iter().filter(|b| near(b.at, bottom_at)) {
            let (x0, x1) = (top.from.max(bottom.from), top.to.min(bottom.to));
            if x1 - x0 >= MIN_CELL {
                band_cells(R::new(x0, top.at, x1, bottom.at), &v, boxes, chunks, page, work, out);
            }
        }
    }
}

/// How much of `a` and `b` lies over the same stretch along x.
fn shared(a: &Rule, b: &Rule) -> f64 {
    (a.to.min(b.to) - a.from.max(b.from)).max(0.0)
}

/// The cells of `band` cut at the dividers that cross it, those that hold only a caption.
fn band_cells(
    band: R,
    verticals: &[&Rule],
    boxes: &[R],
    chunks: &[Chunk],
    page: R,
    work: &mut Work<'_>,
    out: &mut Vec<Candidate>,
) {
    work.charge(verticals.len());
    let mut cuts: Vec<f64> = verticals
        .iter()
        .filter(|v| v.at > band.x0 + DIVIDER_INSET && v.at < band.x1 - DIVIDER_INSET)
        .filter(|v| v.from <= band.y0 + DIVIDER_CROSS * band.h() && v.to >= band.y1 - DIVIDER_CROSS * band.h())
        .map(|v| v.at)
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| near(*a, *b));
    let mut edges = vec![band.x0];
    edges.extend(cuts);
    edges.push(band.x1);
    for pair in edges.windows(2) {
        let &[x0, x1] = pair else { continue };
        let cell = R::new(x0, band.y0, x1, band.y1);
        if cell.w() < MIN_CELL || !plausible(&cell, page) {
            continue;
        }
        work.charge(boxes.len());
        let inside_box = boxes
            .iter()
            .any(|b| b.holds(&cell) || cell.overlap(b) > 0.5 * cell.area());
        if inside_box || !work.ok() {
            continue;
        }
        let inside = contents(&cell, chunks);
        if inside.is_empty() {
            continue;
        }
        if let Some(found) = from_box(&cell, chunks).filter(|f| f.reason == SuggestionReason::CaptionedCell) {
            out.push(found);
        }
    }
}

/// Ruling lines that neither bound a box nor underline text: places to write on.
fn underlines(edges: &Edges, boxes: &[R], chunks: &[Chunk], page: R, work: &mut Work<'_>, out: &mut Vec<Candidate>) {
    let verticals: Vec<&Rule> = edges.vertical.iter().filter(|v| valid(v)).take(MAX_RULES).collect();
    for rule in edges.horizontal.iter().filter(|r| valid(r)).take(MAX_RULES) {
        work.charge(boxes.len() + verticals.len());
        if !work.ok() {
            return;
        }
        let len = rule.to - rule.from;
        if !(MIN_UNDERLINE..=MAX_UNDERLINE * page.w()).contains(&len) || rule.at < page.y0 || rule.at > page.y1 {
            continue;
        }
        let edge_of_box = boxes
            .iter()
            .any(|b| (near(rule.at, b.y0) || near(rule.at, b.y1)) && rule.from >= b.x0 - TOL && rule.to <= b.x1 + TOL);
        let meets_vertical = verticals.iter().any(|v| {
            (near(v.at, rule.from) || near(v.at, rule.to)) && v.from <= rule.at + 3.0 && v.to >= rule.at - 3.0
        });
        if edge_of_box || meets_vertical || underlines_text(rule, chunks) {
            continue;
        }
        let area = R::new(rule.from, rule.at - UNDERLINE_HEIGHT, rule.to, rule.at);
        let mut found = Candidate::new(area, SuggestionReason::Underline);
        found.needs_label = true;
        out.push(found);
        if out.len() >= MAX_CANDIDATES {
            return;
        }
    }
}

/// Whether text sits on `rule` and spans most of it, or starts where it starts: an underlined
/// phrase or a heading's rule, not a blank.
fn underlines_text(rule: &Rule, chunks: &[Chunk]) -> bool {
    let len = rule.to - rule.from;
    band(chunks, rule.at - 16.0, rule.at).iter().any(|c| {
        let on_rule = c.bounds.y1 >= rule.at - 4.0 && c.bounds.y1 <= rule.at + 1.5;
        let spans = c.bounds.x1.min(rule.to) - c.bounds.x0.max(rule.from) >= 0.7 * len;
        c.kind == ChunkKind::Text
            && on_rule
            && (spans || (c.text.chars().count() >= MIN_HEADING && (c.bounds.x0 - rule.from).abs() <= HEADING_INSET))
    })
}

/// The runs of underscores and dots as places to write.
fn blanks(chunks: &[Chunk], out: &mut Vec<Candidate>) {
    for c in chunks.iter().filter(|c| c.kind != ChunkKind::Text) {
        if out.len() >= MAX_CANDIDATES {
            break;
        }
        let bottom = c.bounds.y1 - 0.2 * c.size;
        let area = R::new(c.bounds.x0, bottom - 1.25 * c.size, c.bounds.x1, bottom);
        let reason = if c.kind == ChunkKind::Dots {
            SuggestionReason::Dots
        } else {
            SuggestionReason::Underscores
        };
        let mut found = Candidate::new(area, reason);
        found.needs_label = c.kind == ChunkKind::Dots;
        out.push(found);
    }
}

#[cfg(test)]
mod tests {
    use laminapdf_syntax::CancelToken;

    use super::{R, Work, combs};

    #[test]
    fn touching_cells_of_one_size_are_a_comb_and_a_lone_cell_is_not() {
        let cells: Vec<R> = (0..4)
            .map(|i| R::new(10.0 + 12.0 * f64::from(i), 20.0, 22.0 + 12.0 * f64::from(i), 34.0))
            .collect();
        let (rows, singles) = combs(&cells, &mut Work::new(&CancelToken::new()));
        assert_eq!(rows.len(), 1);
        assert_eq!(singles, Vec::<R>::new());
        assert!((rows[0].w() - 48.0).abs() < 1e-9);
        let apart = [R::new(10.0, 20.0, 22.0, 32.0), R::new(60.0, 20.0, 72.0, 32.0)];
        let (rows, singles) = combs(&apart, &mut Work::new(&CancelToken::new()));
        assert!(rows.is_empty() && singles.len() == 2);
    }

    fn grid() -> crate::tables::Edges {
        use crate::tables::{Edges, Rule};
        let mut edges = Edges::default();
        for i in 0..60 {
            let at = 10.0 + 10.0 * f64::from(i);
            edges.horizontal.push(Rule {
                at,
                from: 10.0,
                to: 610.0,
            });
            edges.vertical.push(Rule {
                at,
                from: 10.0,
                to: 610.0,
            });
        }
        edges
    }

    #[test]
    fn a_cancelled_token_stops_the_box_search_inside_its_loops() {
        let edges = grid();
        let live = CancelToken::new();
        assert!(super::rule_boxes(&edges, 612.0, &mut Work::new(&live)).len() > 100);
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(
            super::rule_boxes(&edges, 612.0, &mut Work::new(&cancelled)),
            Vec::<R>::new()
        );
    }

    #[test]
    fn an_exhausted_budget_stops_the_box_search_the_same_way_every_time() {
        let edges = grid();
        let cancel = CancelToken::new();
        let mut small = Work::new(&cancel);
        small.charge(super::WORK - 50);
        let once = super::rule_boxes(&edges, 612.0, &mut small);
        let mut again = Work::new(&cancel);
        again.charge(super::WORK - 50);
        assert_eq!(once, super::rule_boxes(&edges, 612.0, &mut again));
        assert!(once.len() < 59 * 59);
    }
}
