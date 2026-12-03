//! Which glyphs a set of marks takes (E12 plan §3.1), over glyph boxes in page space: any
//! glyph whose box (its quad joined with its own drawing box) meets an area mark in an area
//! greater than zero, any glyph whose middle line a text mark crosses, invisible text within 1
//! point, and then every glyph of a word a mark takes part of, in scripts written with spaces.
//! Pure geometry and text, so it is tested on its own.

use std::ops::Range;

use laminapdf_text::word_spans;

use super::geometry::{Quad, bounds, grown, overlaps, segment_crosses};

/// How near an invisible glyph may come to a mark and still go: OCR text is often a little off
/// the scan's ink (§3.1).
pub(crate) const OCR_TOLERANCE: f64 = 1.0;

/// What selection reads of a glyph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GlyphIn {
    /// Its quad in page space.
    pub(crate) quad: Quad,
    /// Its own drawing box in page space, where the font gives one.
    pub(crate) ink: Option<Quad>,
    /// Drawn in text rendering mode 3 or 7.
    pub(crate) invisible: bool,
    /// The text it stands for.
    pub(crate) text: String,
    /// Its size in user space.
    pub(crate) size: f64,
    /// A line along the glyph a fifth of an em above its baseline, in page space: low in
    /// every letter's ink whatever the font says of its ascent.
    pub(crate) low_line: Option<(Point, Point)>,
}

/// A point in page space.
type Point = (f64, f64);

/// A mark's box in page space, and whether it marks text (a selection's line box) or an area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MarkBox {
    pub(crate) quad: Quad,
    pub(crate) text: bool,
}

impl GlyphIn {
    /// Whether `mark` takes the glyph. An area takes any glyph its box meets. A text mark is a
    /// selection's line box, which reaches into the lines above and below where the font's
    /// ascent and descent are tall: it takes a glyph when it crosses the glyph's middle line
    /// (halfway between the bottom and the top of its quad) or its low line (a fifth of an em
    /// above its baseline), for any length (E12 plan §3.1). The low line catches a mark drawn
    /// tight round the letters of a font whose stated ascent is far above them.
    fn meets(&self, mark: &MarkBox) -> bool {
        if !mark.text {
            return self.meets_area(&mark.quad);
        }
        let area = if self.invisible {
            grown(&mark.quad, OCR_TOLERANCE)
        } else {
            mark.quad
        };
        let [base_start, base_end, top_end, top_start] = self.quad;
        let mid = |a: (f64, f64), b: (f64, f64)| (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
        segment_crosses(mid(base_start, top_start), mid(base_end, top_end), &area)
            || self.low_line.is_some_and(|(a, b)| segment_crosses(a, b, &area))
    }

    fn meets_area(&self, area: &Quad) -> bool {
        let boxes = std::iter::once(&self.quad).chain(self.ink.as_ref());
        if self.invisible {
            boxes.into_iter().any(|b| overlaps(&grown(b, OCR_TOLERANCE), area))
        } else {
            boxes.into_iter().any(|b| overlaps(b, area))
        }
    }
}

/// A line's text with the glyph each byte of it came from: the glyphs' text in order, with a
/// space where the pen jumps forward over a fifth of the size between two glyphs that have
/// none.
struct LineText {
    text: String,
    /// For each glyph of the line, its bytes in `text`.
    spans: Vec<Range<usize>>,
}

fn line_text(glyphs: &[GlyphIn], line: Range<usize>) -> LineText {
    let mut text = String::new();
    let mut spans = Vec::with_capacity(line.len());
    let mut previous: Option<&GlyphIn> = None;
    for glyph in glyphs.get(line).unwrap_or_default() {
        if let Some(prev) = previous {
            let (end, start) = (prev.quad[1], glyph.quad[0]);
            let gap = (start.0 - end.0).hypot(start.1 - end.1);
            let spaced = prev.text.ends_with(char::is_whitespace) || glyph.text.starts_with(char::is_whitespace);
            if !spaced && gap > 0.2 * prev.size.max(glyph.size) {
                text.push(' ');
            }
        }
        let start = text.len();
        text.push_str(&glyph.text);
        spans.push(start..text.len());
        previous = Some(glyph);
    }
    LineText { text, spans }
}

/// Which of `glyphs` the marks `areas` take: those they meet, then the rest of each word they
/// take part of. `lines` are the glyph ranges of the page's lines; a glyph in no line is taken
/// only when a mark meets it.
pub(crate) fn select(glyphs: &[GlyphIn], lines: &[Range<usize>], marks: &[MarkBox]) -> Vec<bool> {
    let mut taken: Vec<bool> = glyphs.iter().map(|g| marks.iter().any(|m| g.meets(m))).collect();
    for line in lines {
        // Only a line a mark took something on has words to widen.
        if !line.clone().any(|i| taken.get(i).copied().unwrap_or(false)) {
            continue;
        }
        let LineText { text, spans } = line_text(glyphs, line.clone());
        let mut cursor = Cursor::new(&spans);
        for word in word_spans(&text) {
            let members = cursor.meeting(&word.range);
            // In a script written without spaces a word boundary can't be found here, so only
            // the glyphs a mark meets go (§3.1).
            if word.word_like && !word.spaceless {
                take_all_if_any(&mut taken, line.start + members.start..line.start + members.end);
            }
        }
        // Behind the redaction gate until the owner decides #973: the shipped preview keeps
        // UAX #29's words, and the gated preview and apply both take whole tokens.
        #[cfg(laminapdf_unstable_redaction)]
        widen_to_tokens(&text, &spans, line.start, &mut taken);
    }
    taken
}

/// Widens what a line's marks take to whole tokens: the runs of glyphs between white space (or
/// a jump wide enough to read as a space), so an email address, a phone number or a hyphenated
/// name a mark takes part of goes whole (`@example.com`, `555-` and `Jo-` don't stay). A token
/// with a character of a script written without spaces is left as UAX #29 took it: there a
/// token can be a whole sentence. Proposed, pending the owner's decision (#973).
#[cfg(laminapdf_unstable_redaction)]
fn widen_to_tokens(text: &str, spans: &[Range<usize>], first: usize, taken: &mut [bool]) {
    let spaceless: Vec<Range<usize>> = word_spans(text)
        .into_iter()
        .filter(|w| w.spaceless)
        .map(|w| w.range)
        .collect();
    let mut cursor = Cursor::new(spans);
    let mut scripts = Cursor::new(&spaceless);
    let mut start = 0;
    for (at, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        if !c.is_whitespace() {
            continue;
        }
        let range = start..at;
        start = at + c.len_utf8();
        let members = cursor.meeting(&range);
        if range.is_empty() || !scripts.meeting(&range).is_empty() {
            continue;
        }
        take_all_if_any(taken, first + members.start..first + members.end);
    }
}

/// Byte ranges of a line's text in order, met by ranges that also come in order: a cursor that
/// only moves forward, so a line costs time in proportion to its glyphs and words, however many
/// there are of each.
struct Cursor<'s> {
    ranges: &'s [Range<usize>],
    next: usize,
}

impl<'s> Cursor<'s> {
    const fn new(ranges: &'s [Range<usize>]) -> Self {
        Self { ranges, next: 0 }
    }

    /// The ranges (by position) that meet `range`; `range` must not start before the one
    /// asked for last.
    fn meeting(&mut self, range: &Range<usize>) -> Range<usize> {
        while self.ranges.get(self.next).is_some_and(|r| r.end <= range.start) {
            self.next += 1;
            #[cfg(test)]
            STEPS.with(|n| n.set(n.get() + 1));
        }
        let mut end = self.next;
        while self.ranges.get(end).is_some_and(|r| r.start < range.end) {
            end += 1;
            #[cfg(test)]
            STEPS.with(|n| n.set(n.get() + 1));
        }
        self.next..end
    }
}

// How many ranges the cursors stepped over, for the test that bounds a line's work.
#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Takes every glyph of `members` when a mark took any of them.
fn take_all_if_any(taken: &mut [bool], members: Range<usize>) {
    let Some(slots) = taken.get_mut(members) else { return };
    if slots.iter().any(|t| *t) {
        slots.fill(true);
    }
}

/// One removed stretch: consecutive taken glyphs of one line, all visible or all invisible.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stretch {
    /// Its glyphs, indices into the page's glyphs.
    pub(crate) glyphs: Range<usize>,
    /// Its text, white space collapsed.
    pub(crate) text: String,
    /// Whether its glyphs are invisible (an OCR layer).
    pub(crate) invisible: bool,
}

/// The stretches of taken glyphs, line by line in order.
pub(crate) fn stretches(glyphs: &[GlyphIn], lines: &[Range<usize>], taken: &[bool]) -> Vec<Stretch> {
    let mut out = Vec::new();
    for line in lines {
        if !line.clone().any(|i| taken.get(i).copied().unwrap_or(false)) {
            continue;
        }
        let LineText { text, spans } = line_text(glyphs, line.clone());
        let mut current: Option<(usize, bool)> = None;
        let close = |from: usize, to: usize, invisible: bool, out: &mut Vec<Stretch>| {
            let (Some(a), Some(b)) = (spans.get(from - line.start), spans.get(to - 1 - line.start)) else {
                return;
            };
            let words = text.get(a.start..b.end).unwrap_or_default();
            out.push(Stretch {
                glyphs: from..to,
                text: words.split_whitespace().collect::<Vec<_>>().join(" "),
                invisible,
            });
        };
        for i in line.clone() {
            let glyph = glyphs.get(i);
            let is_taken = taken.get(i).copied().unwrap_or(false);
            let invisible = glyph.is_some_and(|g| g.invisible);
            match current {
                Some((start, inv)) if !is_taken || inv != invisible => {
                    close(start, i, inv, &mut out);
                    current = is_taken.then_some((i, invisible));
                }
                None if is_taken => current = Some((i, invisible)),
                _ => {}
            }
        }
        if let Some((start, inv)) = current {
            close(start, line.end, inv, &mut out);
        }
    }
    out
}

/// The box a stretch's glyphs cover, along their line: from the first glyph's baseline start to
/// the farthest glyph's end, across the tallest glyph. `None` for a stretch with no glyphs.
pub(crate) fn covers(glyphs: &[GlyphIn]) -> Option<Quad> {
    let (along, up, origin) = frame(glyphs)?;
    let (mut lo, mut hi, mut down, mut top) = (f64::INFINITY, f64::NEG_INFINITY, 0.0_f64, 0.0_f64);
    for g in glyphs {
        for p in std::iter::once(&g.quad).chain(g.ink.as_ref()).flatten() {
            let d = (p.0 - origin.0, p.1 - origin.1);
            let a = d.0 * along.0 + d.1 * along.1;
            let u = d.0 * up.0 + d.1 * up.1;
            lo = lo.min(a);
            hi = hi.max(a);
            down = down.min(u);
            top = top.max(u);
        }
    }
    Some(oriented(origin, along, up, lo, hi, down, top))
}

/// The fixed 2 em box a stretch is redrawn as (§3.2): it starts where the stretch starts in
/// writing order (its far end on a right-to-left line), 2 em of its first glyph's size long,
/// as tall as the glyphs.
pub(crate) fn snapped(glyphs: &[GlyphIn], right_to_left: bool) -> Option<Quad> {
    let first = glyphs.first()?;
    let full = covers(glyphs)?;
    let (along, up, origin) = frame(glyphs)?;
    let along_of = |p: (f64, f64)| (p.0 - origin.0) * along.0 + (p.1 - origin.1) * along.1;
    let up_of = |p: (f64, f64)| (p.0 - origin.0) * up.0 + (p.1 - origin.1) * up.1;
    let (lo, hi) = full
        .iter()
        .map(|p| along_of(*p))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
    let (down, top) = full
        .iter()
        .map(|p| up_of(*p))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
    let width = 2.0 * first.size;
    let (start, end) = if right_to_left {
        (hi - width, hi)
    } else {
        (lo, lo + width)
    };
    Some(oriented(origin, along, up, start, end, down, top))
}

/// A line's direction along it, its direction up, and its origin, in page space.
type LineFrame = ((f64, f64), (f64, f64), (f64, f64));

/// The unit vectors along and up a stretch's line, in page space, and its first glyph's
/// baseline start. Along runs from the first glyph's baseline start to its end (to the last
/// glyph's end when the first has no width); up is along turned towards the glyph's top.
fn frame(glyphs: &[GlyphIn]) -> Option<LineFrame> {
    let first = glyphs.first()?;
    let last = glyphs.last()?;
    let origin = first.quad[0];
    let unit = |d: (f64, f64)| {
        let len = d.0.hypot(d.1);
        (len > 1e-9).then(|| (d.0 / len, d.1 / len))
    };
    let along = unit((first.quad[1].0 - origin.0, first.quad[1].1 - origin.1))
        .or_else(|| unit((last.quad[1].0 - origin.0, last.quad[1].1 - origin.1)))
        .unwrap_or((1.0, 0.0));
    // Turned a quarter, towards where the glyph's top is (y down in page space).
    let top = (first.quad[3].0 - origin.0, first.quad[3].1 - origin.1);
    let left = (along.1, -along.0);
    let up = if left.0 * top.0 + left.1 * top.1 >= 0.0 {
        left
    } else {
        (-left.0, -left.1)
    };
    Some((along, up, origin))
}

/// The quad from `lo` to `hi` along and `down` to `top` up, from `origin`.
fn oriented(origin: (f64, f64), along: (f64, f64), up: (f64, f64), lo: f64, hi: f64, down: f64, top: f64) -> Quad {
    let at = |a: f64, u: f64| (origin.0 + along.0 * a + up.0 * u, origin.1 + along.1 * a + up.1 * u);
    [at(lo, down), at(hi, down), at(hi, top), at(lo, top)]
}

/// The axis-aligned box around a quad.
pub(crate) fn box_of(q: &Quad) -> [f64; 4] {
    bounds(q.iter().copied()).unwrap_or([0.0; 4])
}

#[cfg(test)]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "a page of one line: its glyph range, listed as the page's lines"
)]
mod tests {
    use super::super::geometry::rect_quad;
    use super::*;

    /// Glyphs of `text`, each 6 points wide, 12 high, from `x` on the baseline y = 100.
    fn line(text: &str, x: f64) -> Vec<GlyphIn> {
        text.chars()
            .enumerate()
            .map(|(i, c)| {
                let x0 = x + 6.0 * f64::from(u32::try_from(i).unwrap());
                GlyphIn {
                    quad: [(x0, 100.0), (x0 + 6.0, 100.0), (x0 + 6.0, 88.0), (x0, 88.0)],
                    ink: None,
                    invisible: false,
                    text: c.to_string(),
                    size: 10.0,
                    low_line: None,
                }
            })
            .collect()
    }

    fn area(r: [f64; 4]) -> MarkBox {
        MarkBox {
            quad: rect_quad(r),
            text: false,
        }
    }

    fn texts(glyphs: &[GlyphIn], taken: &[bool]) -> String {
        glyphs
            .iter()
            .zip(taken)
            .map(|(g, t)| if *t { g.text.as_str() } else { "_" })
            .collect()
    }

    #[test]
    fn a_mark_over_part_of_a_word_takes_the_whole_word() {
        let glyphs = line("Mr John Smith", 0.0);
        // Over "hn" of John only.
        let taken = select(&glyphs, &[0..13], &[area([32.0, 90.0, 40.0, 95.0])]);
        assert_eq!(texts(&glyphs, &taken), "___John______");
    }

    #[cfg(laminapdf_unstable_redaction)]
    #[test]
    fn a_mark_over_part_of_an_email_a_phone_number_or_a_hyphenated_name_takes_it_whole() {
        for (text, mark, want) in [
            // Over "smith" of the address.
            (
                "to john.smith@example.com now",
                [48.0, 90.0, 60.0, 95.0],
                "___john.smith@example.com____",
            ),
            // Over "1234".
            ("call 555-1234 today", [62.0, 90.0, 70.0, 95.0], "_____555-1234______"),
            // Over "Ann".
            ("Dear Jo-Ann,", [44.0, 90.0, 50.0, 95.0], "_____Jo-Ann,"),
        ] {
            let glyphs = line(text, 0.0);
            let taken = select(&glyphs, &[0..glyphs.len()], &[area(mark)]);
            assert_eq!(texts(&glyphs, &taken), want, "{text}");
        }
    }

    #[test]
    fn widening_a_line_to_whole_words_costs_work_in_proportion_to_its_glyphs() {
        // 4,000 two-letter words on one line, the first met by a mark.
        let text = "ab ".repeat(4000);
        let glyphs = line(&text, 0.0);
        STEPS.with(|n| n.set(0));
        let _ = select(&glyphs, &[0..glyphs.len()], &[area([1.0, 90.0, 2.0, 95.0])]);
        let steps = STEPS.with(std::cell::Cell::get);
        assert!(steps <= 4 * glyphs.len(), "{steps} steps for {} glyphs", glyphs.len());
    }

    #[test]
    fn a_mark_touching_a_glyph_only_at_its_edge_takes_nothing() {
        let glyphs = line("ab cd", 0.0);
        // Exactly the space: it shares an edge with "b" and with "c".
        let taken = select(&glyphs, &[0..5], &[area([12.0, 80.0, 18.0, 100.0])]);
        assert_eq!(texts(&glyphs, &taken), "__ __");
    }

    #[test]
    fn a_glyph_partly_inside_goes() {
        let glyphs = line("ab cd", 0.0);
        // Its last 0.1 point of "a".
        let taken = select(&glyphs, &[0..5], &[area([5.9, 90.0, 5.95, 92.0])]);
        assert_eq!(texts(&glyphs, &taken), "ab___");
    }

    #[test]
    fn ink_outside_the_quad_counts() {
        let mut glyphs = line("ab cd", 0.0);
        // "d" draws a tail well under its quad.
        glyphs[4].ink = Some(rect_quad([24.0, 88.0, 30.0, 110.0]));
        let taken = select(&glyphs, &[0..5], &[area([0.0, 105.0, 40.0, 120.0])]);
        assert_eq!(texts(&glyphs, &taken), "___cd");
    }

    #[test]
    fn invisible_text_within_a_point_goes_and_visible_text_does_not() {
        let mut glyphs = line("ocr", 0.0);
        let visible = select(&glyphs, &[0..3], &[area([0.0, 100.5, 18.0, 110.0])]);
        for g in &mut glyphs {
            g.invisible = true;
        }
        let invisible = select(&glyphs, &[0..3], &[area([0.0, 100.5, 18.0, 110.0])]);
        assert_eq!(
            (texts(&glyphs, &visible), texts(&glyphs, &invisible)),
            ("___".to_owned(), "ocr".to_owned())
        );
    }

    #[test]
    fn a_spaceless_script_takes_only_the_glyphs_met() {
        let glyphs = line("王小明", 0.0);
        let taken = select(&glyphs, &[0..3], &[area([7.0, 90.0, 11.0, 95.0])]);
        assert_eq!(texts(&glyphs, &taken), "_小_");
    }

    #[test]
    fn a_word_across_a_tj_gap_is_one_word_and_a_wide_gap_splits_it() {
        let mut glyphs = line("Johnny", 0.0);
        // A wide gap before the second "n": two words, "Joh" and "nny".
        for g in glyphs.iter_mut().skip(3) {
            for p in &mut g.quad {
                p.0 += 10.0;
            }
        }
        let taken = select(&glyphs, &[0..6], &[area([1.0, 90.0, 2.0, 95.0])]);
        assert_eq!(texts(&glyphs, &taken), "Joh___");
    }

    #[test]
    fn stretches_follow_lines_and_keep_their_text() {
        let mut glyphs = line("Mr John Smith", 0.0);
        glyphs.extend(line("Jo Ann", 0.0).into_iter().map(|mut g| {
            for p in &mut g.quad {
                p.1 += 20.0;
            }
            g
        }));
        let lines = [0..13, 13..19];
        let taken = select(&glyphs, &lines, &[area([20.0, 90.0, 60.0, 115.0])]);
        let found: Vec<(Range<usize>, String)> = stretches(&glyphs, &lines, &taken)
            .into_iter()
            .map(|s| (s.glyphs, s.text))
            .collect();
        assert_eq!(
            found,
            vec![(3..13, "John Smith".to_owned()), (16..19, "Ann".to_owned())]
        );
    }

    #[test]
    fn the_snapped_box_is_two_em_from_the_stretch_start() {
        let glyphs = line("Smith", 30.0);
        let ltr = snapped(&glyphs, false).map(|q| box_of(&q));
        let rtl = snapped(&glyphs, true).map(|q| box_of(&q));
        assert_eq!(
            (ltr, rtl),
            (Some([30.0, 88.0, 50.0, 100.0]), Some([40.0, 88.0, 60.0, 100.0]))
        );
    }

    #[test]
    fn covers_spans_every_glyph_and_its_ink() {
        let mut glyphs = line("ab", 10.0);
        glyphs[1].ink = Some(rect_quad([16.0, 80.0, 25.0, 104.0]));
        assert_eq!(covers(&glyphs).map(|q| box_of(&q)), Some([10.0, 80.0, 25.0, 104.0]));
    }

    /// Glyphs of `text` 6 points wide in a font whose ascent and descent are 1000 and −300 at 12
    /// points, on the baseline `y` (page space, y down).
    fn tall_line(text: &str, y: f64) -> Vec<GlyphIn> {
        let mut glyphs = line(text, 0.0);
        for g in &mut glyphs {
            let (x0, x1) = (g.quad[0].0, g.quad[1].0);
            g.quad = [(x0, y + 3.6), (x1, y + 3.6), (x1, y - 12.0), (x0, y - 12.0)];
            g.low_line = Some(((x0, y - 2.4), (x1, y - 2.4)));
        }
        glyphs
    }

    /// The same glyphs in a font whose stated ascent is 2600: the quad's middle line is 13
    /// points above the baseline, far above the letters.
    fn towering_line(text: &str, y: f64) -> Vec<GlyphIn> {
        let mut glyphs = tall_line(text, y);
        for g in &mut glyphs {
            let (x0, x1) = (g.quad[0].0, g.quad[1].0);
            g.quad = [(x0, y + 4.8), (x1, y + 4.8), (x1, y - 31.2), (x0, y - 31.2)];
        }
        glyphs
    }

    #[test]
    fn a_text_mark_tight_round_letters_takes_them_however_tall_the_font_says_it_is() {
        let glyphs = towering_line("SECRET", 100.0);
        // Another tool's line box: 3 points under the baseline to 10 above it.
        let mark = MarkBox {
            quad: rect_quad([0.0, 90.0, 36.0, 103.0]),
            text: true,
        };
        let taken = select(&glyphs, &[0..6], &[mark]);
        assert_eq!(texts(&glyphs, &taken), "SECRET");
    }

    #[test]
    fn a_text_mark_over_one_line_takes_nothing_from_the_next_where_their_boxes_overlap() {
        let mut glyphs = tall_line("Alpha", 100.0);
        glyphs.extend(tall_line("Bravo Charlie", 114.0));
        let lines = [0..5, 5..18];
        // The selection's box of "Alpha": its quads' extent, 88 to 103.6, which reaches 1.6
        // points into the next line's boxes (102 to 117.6).
        let mark = MarkBox {
            quad: rect_quad([0.0, 88.0, 30.0, 103.6]),
            text: true,
        };
        let taken = select(&glyphs, &lines, &[mark]);
        assert_eq!(texts(&glyphs, &taken), "Alpha_____________");
        // As an area, the same box meets the next line's boxes and takes its first word.
        let taken = select(&glyphs, &lines, &[area([0.0, 88.0, 30.0, 103.6])]);
        assert_eq!(texts(&glyphs, &taken), "AlphaBravo________");
    }
}
