//! The text beside a place to write: its label.

use super::geom::R;
use super::text::{Chunk, ChunkKind, band};

/// The longest label kept (characters).
const MAX_LABEL: usize = 120;
/// How far a label may be before a field on its line (points).
const LEFT_REACH: f64 = 220.0;
/// How far apart (in font sizes) two chunks of one label may be.
const WORD_GAP: f64 = 1.2;
/// How much of the narrower of a caption and its field the two must share along x (a share).
const CAPTION_OVERLAP: f64 = 0.33;
/// How far a caption may be above or below a field, edge to edge (points).
const CAPTION_GAP: f64 = 14.0;

/// Where a label was found, for the cases that treat the sides differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// `text` trimmed of the colon, underscores and dots that trail a label, on one line.
pub(crate) fn clean(text: &str) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = joined.trim_matches(|c: char| c == ':' || c == '_' || c == '.' || c.is_whitespace());
    let kept: String = trimmed.chars().take(MAX_LABEL).collect();
    (!kept.is_empty() && kept.chars().any(char::is_alphanumeric)).then_some(kept)
}

fn texts(chunks: &[Chunk], y0: f64, y1: f64) -> impl Iterator<Item = &Chunk> {
    band(chunks, y0, y1).iter().filter(|c| c.kind == ChunkKind::Text)
}

/// The label a place has: for a square, the text after it, else before it; for a field, the
/// text before it on its line, above it, or below it. `None` when nothing is near.
pub(crate) fn find(rect: &R, square: bool, chunks: &[Chunk]) -> Option<(String, Side)> {
    let order: [Side; 4] = if square {
        [Side::Right, Side::Left, Side::Above, Side::Below]
    } else {
        [Side::Left, Side::Above, Side::Below, Side::Right]
    };
    for side in order {
        if !square && side == Side::Right {
            break;
        }
        let found = match side {
            Side::Left => before(rect, chunks),
            Side::Right => after(rect, chunks),
            Side::Above => above(rect, chunks),
            Side::Below => below(rect, chunks),
        };
        if let Some(text) = found.and_then(|t| clean(&t)) {
            return Some((text, side));
        }
    }
    None
}

/// The chunk nearest to the left on `rect`'s line, with those chained before it.
fn before(rect: &R, chunks: &[Chunk]) -> Option<String> {
    let line: Vec<&Chunk> = texts(chunks, rect.y0 - 2.0, rect.y1 + 3.0)
        .filter(|c| c.bounds.x1 <= rect.x0 + 3.0 && rect.x0 - c.bounds.x1 <= LEFT_REACH)
        .collect();
    let mut nearest = line
        .iter()
        .copied()
        .max_by(|a, b| a.bounds.x1.total_cmp(&b.bounds.x1))?;
    let mut parts = vec![nearest];
    while parts.len() < 4 {
        let size = nearest.size.max(1.0);
        let next = line
            .iter()
            .copied()
            .filter(|c| c.bounds.x1 <= nearest.bounds.x0 + 1.0 && nearest.bounds.x0 - c.bounds.x1 <= WORD_GAP * size)
            .max_by(|a, b| a.bounds.x1.total_cmp(&b.bounds.x1));
        match next {
            Some(c) => {
                parts.push(c);
                nearest = c;
            }
            None => break,
        }
    }
    parts.reverse();
    Some(parts.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" "))
}

/// The chunk just after `rect` on its line, with those chained after it.
fn after(rect: &R, chunks: &[Chunk]) -> Option<String> {
    let line: Vec<&Chunk> = texts(chunks, rect.y0 - 2.0, rect.y1 + 2.0)
        .filter(|c| c.bounds.x0 >= rect.x1 - 2.0 && c.bounds.x0 - rect.x1 <= CAPTION_GAP)
        .collect();
    let mut nearest = line
        .iter()
        .copied()
        .min_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0))?;
    let mut parts = vec![nearest];
    while parts.len() < 4 {
        let size = nearest.size.max(1.0);
        let next = texts(chunks, nearest.bounds.y0, nearest.bounds.y1)
            .filter(|c| c.bounds.x0 >= nearest.bounds.x1 - 1.0 && c.bounds.x0 - nearest.bounds.x1 <= WORD_GAP * size)
            .min_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        match next {
            Some(c) if c.bounds.x0 > nearest.bounds.x0 => {
                parts.push(c);
                nearest = c;
            }
            _ => break,
        }
    }
    Some(parts.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" "))
}

/// The nearest chunk over `rect`, close enough and over part of it.
fn above(rect: &R, chunks: &[Chunk]) -> Option<String> {
    texts(chunks, rect.y0 - CAPTION_GAP - 8.0, rect.y0)
        .filter(|c| {
            c.bounds.y1 <= rect.y0 + 2.0
                && rect.y0 - c.bounds.y1 <= CAPTION_GAP
                && c.bounds.x0 <= rect.x1 - 4.0
                && c.bounds.x1 >= rect.x0 + 4.0
        })
        .max_by(|a, b| {
            a.bounds
                .y1
                .total_cmp(&b.bounds.y1)
                .then(b.bounds.x0.total_cmp(&a.bounds.x0))
        })
        .map(|c| c.text.clone())
}

/// The nearest chunk under `rect`, close enough and under at least a third of it.
fn below(rect: &R, chunks: &[Chunk]) -> Option<String> {
    texts(chunks, rect.y1, rect.y1 + CAPTION_GAP + 10.0)
        .filter(|c| {
            c.bounds.y0 >= rect.y1 - 1.0
                && c.bounds.y0 - rect.y1 <= CAPTION_GAP - 2.0
                && c.bounds.x_overlap(rect) >= CAPTION_OVERLAP * c.bounds.w().min(rect.w())
        })
        .min_by(|a, b| {
            a.bounds
                .y0
                .total_cmp(&b.bounds.y0)
                .then(a.bounds.x0.total_cmp(&b.bounds.x0))
        })
        .map(|c| c.text.clone())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn a_label_loses_its_colon_and_blanks() {
        assert_eq!(clean("  Name: ").as_deref(), Some("Name"));
        assert_eq!(clean("Date of birth ____").as_deref(), Some("Date of birth"));
        assert_eq!(clean(":"), None);
        assert_eq!(clean("..."), None);
    }
}
