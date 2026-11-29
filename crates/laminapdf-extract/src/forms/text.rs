//! The page's text as pieces on one line: words and phrases that labels are read from, and the
//! runs of underscores or dots that stand for a blank.

use laminapdf_text::{Glyph, PageText};

use super::geom::R;

/// The most glyphs one page's detection reads.
const MAX_GLYPHS: usize = 200_000;
/// Underscores in a row that make a blank.
pub(crate) const MIN_UNDERSCORES: usize = 4;
/// Dots in a row that make a blank (a table of contents has them too, which a label must tell).
pub(crate) const MIN_DOTS: usize = 10;

/// What a chunk holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChunkKind {
    Text,
    Underscores,
    Dots,
}

/// A piece of one line of text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chunk {
    pub(crate) text: String,
    /// Its box in page space.
    pub(crate) bounds: R,
    pub(crate) size: f64,
    pub(crate) kind: ChunkKind,
    /// How many glyphs make it.
    pub(crate) glyphs: usize,
}

fn glyph_box(g: &Glyph) -> R {
    let xs = g.quad.iter().map(|p| p.x.get());
    let ys = g.quad.iter().map(|p| p.y.get());
    R::new(
        xs.clone().fold(f64::INFINITY, f64::min),
        ys.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.fold(f64::NEG_INFINITY, f64::max),
    )
}

fn class(text: &str) -> ChunkKind {
    if !text.is_empty() && text.chars().all(|c| c == '_') {
        ChunkKind::Underscores
    } else if !text.is_empty() && text.chars().all(|c| matches!(c, '.' | '\u{2026}' | '\u{b7}')) {
        ChunkKind::Dots
    } else {
        ChunkKind::Text
    }
}

/// An open chunk while its run is walked.
struct Open {
    chunk: Chunk,
    text_len: usize,
}

impl Open {
    fn start(g: &Glyph, bounds: R, kind: ChunkKind) -> Self {
        Self {
            chunk: Chunk {
                text: g.text.clone(),
                bounds,
                size: g.size,
                kind,
                glyphs: 1,
            },
            text_len: g.text.chars().count(),
        }
    }

    /// Whether `g`, at `bounds`, continues this chunk: the same class, on the same line, and
    /// close to its end.
    fn continues(&self, kind: ChunkKind, bounds: &R) -> bool {
        let b = &self.chunk.bounds;
        let size = self.chunk.size.max(1.0);
        kind == self.chunk.kind
            && (bounds.cy() - b.cy()).abs() <= 0.4 * size
            && bounds.x0 - b.x1 <= 1.2 * size
            && bounds.x1 >= b.x0
    }

    fn push(&mut self, g: &Glyph, bounds: R) {
        let size = self.chunk.size;
        // A visible gap is a space, unless the text has one there already.
        if bounds.x0 - self.chunk.bounds.x1 > 0.25 * size
            && !self.chunk.text.ends_with(char::is_whitespace)
            && !g.text.starts_with(char::is_whitespace)
        {
            self.chunk.text.push(' ');
        }
        self.chunk.text.push_str(&g.text);
        self.chunk.bounds = self.chunk.bounds.union(&bounds);
        self.chunk.glyphs += 1;
        self.text_len += g.text.chars().count();
    }

    /// The finished chunk, or nothing when it holds no text or too short a blank.
    fn finish(self) -> Option<Chunk> {
        let mut chunk = self.chunk;
        match chunk.kind {
            ChunkKind::Underscores if self.text_len < MIN_UNDERSCORES => return None,
            ChunkKind::Dots if self.text_len < MIN_DOTS => return None,
            _ => {}
        }
        if chunk.kind == ChunkKind::Text {
            chunk.text = chunk.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if chunk.text.is_empty() {
                return None;
            }
        }
        Some(chunk)
    }
}

/// The page's visible text as chunks, run by run: within a run, a new chunk starts where the
/// kind of character changes (words, underscores, dots), the line changes or the pen jumps
/// over a gap wider than a space and a bit.
pub(crate) fn chunks(text: &PageText) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut seen = 0usize;
    for run in &text.runs {
        if run.invisible || run.vertical {
            continue;
        }
        let mut open: Option<Open> = None;
        for g in text.glyphs.get(run.glyphs.clone()).unwrap_or_default() {
            seen += 1;
            if seen > MAX_GLYPHS {
                break;
            }
            let bounds = glyph_box(g);
            if g.invisible || !bounds.finite() || bounds.w() < 0.0 {
                continue;
            }
            let kind = class(&g.text);
            match open.as_mut() {
                Some(o) if o.continues(kind, &bounds) => o.push(g, bounds),
                _ => {
                    out.extend(open.take().and_then(Open::finish));
                    open = Some(Open::start(g, bounds, kind));
                }
            }
        }
        out.extend(open.and_then(Open::finish));
    }
    out.sort_by(|a, b| {
        a.bounds
            .cy()
            .total_cmp(&b.bounds.cy())
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    out
}

/// The chunks (of [`chunks`]'s order) whose vertical centre lies in `y0..=y1`.
pub(crate) fn band(chunks: &[Chunk], y0: f64, y1: f64) -> &[Chunk] {
    let start = chunks.partition_point(|c| c.bounds.cy() < y0);
    let end = chunks.partition_point(|c| c.bounds.cy() <= y1);
    chunks.get(start..end.max(start)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{ChunkKind, class};

    #[test]
    fn underscores_and_dots_are_blanks_and_words_are_text() {
        assert_eq!(class("___"), ChunkKind::Underscores);
        assert_eq!(class("..."), ChunkKind::Dots);
        assert_eq!(class("_a"), ChunkKind::Text);
        assert_eq!(class(""), ChunkKind::Text);
    }
}
