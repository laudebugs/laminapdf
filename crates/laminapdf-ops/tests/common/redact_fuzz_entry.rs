//! The `redact` fuzz target's entry point, shared with `tests/redact_regressions.rs` (ADR 0018
//! tier 9): arbitrary bytes read as a PDF get marks of areas the bytes themselves pick on the
//! first page, and applying them either refuses with an error or takes out every glyph the marks
//! selected. Behind the same `cfg` as the engine it exercises.
#![cfg(laminapdf_unstable_redaction)]

use laminapdf_build::AnnotationAppearances;
use laminapdf_model::UserSpaceRect;
use laminapdf_ops::{ApplyRedactions, Document, MarkRedaction, Op, Origin, RedactArea, redaction_selection};
use laminapdf_text::TextExtractor;

/// A stretch shorter than this (in bytes) can show up in what is left by chance.
const CHANCE: usize = 6;

/// `text`'s words: a selection spells the gaps between words, the glyphs don't, so only the
/// words are compared.
fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// `text` without white space, for a page that places its words apart rather than spelling the
/// gaps.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The first page's text, its glyphs in content order; empty when the page can't be read.
fn page_text(doc: &Document) -> String {
    let Ok(pages) = doc.pages() else {
        return String::new();
    };
    let Some(page) = pages.get(0) else {
        return String::new();
    };
    TextExtractor::new()
        .page(doc, &page)
        .map(|text| text.glyphs.iter().map(|g| g.text.as_str()).collect())
        .unwrap_or_default()
}

/// A page's text, read both ways the check compares a stretch with it.
pub struct PageText {
    /// Split where a glyph is white space, so two kept words a removed one stood between never
    /// join up to spell it.
    words: Vec<String>,
    /// With no white space, for a page whose glyphs spell no gap between words.
    compact: String,
}

impl PageText {
    fn of(doc: &Document) -> Self {
        Self::from_text(&page_text(doc))
    }

    /// The page whose glyphs, in content order, spell `text`.
    pub fn from_text(text: &str) -> Self {
        Self {
            words: words(text),
            compact: compact(text),
        }
    }

    /// How often `stretch` stood on the page before (`self`) and stands on it `after`, both read
    /// the same way: word by word, or, when the page before never separated the stretch's words,
    /// with no white space. The way is chosen from the page before alone: on the page after, kept
    /// words moved together can spell the stretch with no space, and must not count.
    pub fn occurrences(&self, after: &Self, stretch: &[String]) -> (usize, usize) {
        let was = occurrences(stretch, &self.words);
        if was > 0 || stretch.len() < 2 {
            return (was, occurrences(stretch, &after.words));
        }
        let joined = stretch.concat();
        (
            self.compact.matches(joined.as_str()).count(),
            after.compact.matches(joined.as_str()).count(),
        )
    }
}

/// How often the words of `stretch` stand in `page` in a row: its first word may end a word of
/// the page and its last begin one (a selection can start or stop inside a word), and any word
/// between must match whole. A single word counts wherever it appears inside a page word.
fn occurrences(stretch: &[String], page: &[String]) -> usize {
    match stretch {
        [] => 0,
        [word] => page.iter().map(|w| w.matches(word.as_str()).count()).sum(),
        [first, middle @ .., last] => page
            .windows(stretch.len())
            .filter(|run| {
                run.first().is_some_and(|w| w.ends_with(first.as_str()))
                    && run.last().is_some_and(|w| w.starts_with(last.as_str()))
                    && run.get(1..run.len() - 1) == Some(middle)
            })
            .count(),
    }
}

/// FNV-1a over `data`: the same bytes always pick the same areas.
fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A small generator seeded from the input, so the same bytes always pick the same areas.
struct Picks(u64);

impl Picks {
    /// A number below `modulo`.
    fn below(&mut self, modulo: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from((self.0 >> 33) % u64::from(modulo)).unwrap_or(0)
    }
}

/// Up to three areas on a US Letter page: the first is the top half of the page for an even
/// pick (what the corpus tier of `tests/redaction_apply.rs` marks), the others lie where the
/// input puts them, large enough to cover a word and sometimes the whole page.
fn areas(data: &[u8]) -> Vec<RedactArea> {
    let mut picks = Picks(hash(data));
    let count = 1 + picks.below(3);
    (0..count)
        .map(|i| {
            if i == 0 && picks.below(2) == 0 {
                return RedactArea::area(UserSpaceRect::from_corners(-1.0e4, 396.0, 1.0e4, 1.0e4));
            }
            let (x, y) = (f64::from(picks.below(612)), f64::from(picks.below(792)));
            let (w, h) = (20.0 + f64::from(picks.below(600)), 8.0 + f64::from(picks.below(400)));
            RedactArea::area(UserSpaceRect::from_corners(x, y, x + w, y + h))
        })
        .collect()
}

/// Reads `data` as a PDF, marks and applies the areas it picks on the first page, and checks that
/// each stretch of text the marks selected is on the page fewer times.
///
/// # Panics
/// When applying succeeds but a selected stretch of more than [`CHANCE`] bytes is on the page as
/// often as before, or on any panic inside the engine.
pub fn redact(data: &[u8]) {
    let Ok(doc) = Document::open(data.to_vec(), laminapdf_cos::OpenOptions::default()) else {
        return;
    };
    let mut doc = doc.with_appearances(AnnotationAppearances);
    let Some(page) = doc.pages().ok().and_then(|p| p.get(0).map(|p| p.id().clone())) else {
        return;
    };
    let areas = areas(data);
    let before = PageText::of(&doc);
    let taken: Vec<String> = redaction_selection(&doc, &page, &areas)
        .map(|s| s.stretches.into_iter().map(|s| s.text).collect())
        .unwrap_or_default();
    let ops: Vec<Op> = areas
        .into_iter()
        .map(|area| MarkRedaction::new(page.clone(), area).into())
        .collect();
    let Ok(marked) = doc.apply_all(Origin::Local, ops) else {
        return;
    };
    let apply = ApplyRedactions::new(marked.created_annotations, Vec::new());
    if doc.apply_all(Origin::Local, [Op::from(apply)]).is_err() {
        return;
    }
    let left = PageText::of(&doc);
    // The same words may stand outside the marks, so what is checked is that there are fewer of
    // them than before. A stretch of glyphs no rule mapped (U+FFFD) isn't judged: every unmapped
    // glyph reads the same, so its count can't tell the removed ones from those kept.
    let judged = taken
        .iter()
        .map(|text| words(text))
        .filter(|stretch| stretch.iter().map(String::len).sum::<usize>() > CHANCE)
        .filter(|stretch| !stretch.iter().any(|word| word.contains(char::REPLACEMENT_CHARACTER)));
    for stretch in judged {
        let (was, is) = before.occurrences(&left, &stretch);
        // A stretch the glyphs don't spell the same way (a ligature, a mapped character) isn't judged.
        assert!(
            was == 0 || is < was,
            "{} is still on the page {is} times, was {was}",
            stretch.join(" ")
        );
    }
}
