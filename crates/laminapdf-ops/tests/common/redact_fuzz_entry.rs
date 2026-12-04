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

/// `text` without white space: a selection spells the gaps between words, the glyphs don't.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The page's text, glyph by glyph; empty when the page can't be read.
fn page_text(doc: &Document) -> String {
    let Ok(pages) = doc.pages() else {
        return String::new();
    };
    let Some(page) = pages.get(0) else {
        return String::new();
    };
    TextExtractor::new()
        .page(doc, &page)
        .map(|text| compact(&text.glyphs.iter().map(|g| g.text.as_str()).collect::<String>()))
        .unwrap_or_default()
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
    let before = page_text(&doc);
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
    let left = page_text(&doc);
    // The same words may stand outside the marks, so what is checked is that there are fewer of
    // them than before.
    for stretch in taken.iter().map(|t| compact(t)).filter(|t| t.len() > CHANCE) {
        let (was, is) = (
            before.matches(stretch.as_str()).count(),
            left.matches(stretch.as_str()).count(),
        );
        // A stretch the glyphs don't spell the same way (a ligature, a mapped character) isn't judged.
        assert!(
            was == 0 || is < was,
            "{stretch} is still on the page {is} times, was {was}"
        );
    }
}
