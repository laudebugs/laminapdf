//! From places to suggestions: which overlap or lie under a widget, what each is called, what
//! kind it is, and which small squares are one radio group.

use laminapdf_syntax::CancelToken;

use super::geom::{R, near};
use super::label::{self, Side};
use super::shapes::{Candidate, Work};
use super::text::{Chunk, ChunkKind, band};
use super::{FieldSuggestion, MAX_CANDIDATES, SuggestedKind, SuggestionReason};

/// A field this tall or taller takes several lines (points).
const MULTILINE: f64 = 36.0;
/// The most a place may overlap a widget before it counts as covered, as a share of the place.
const COVERED: f64 = 0.2;
/// The most a place may overlap an earlier one before it counts as the same, as a share of the
/// smaller.
const SAME: f64 = 0.5;

/// The longest label a caption over or under a line may have (characters).
const MAX_CAPTION: usize = 48;

/// How far a leader's dots may run into the place they lead to, and how far short of it they may
/// stop (points): the dots of `Cash ........ [ ]` end at or just before the box.
const LEADER_OVERLAP: f64 = 15.0;
const LEADER_REACH: f64 = 40.0;
/// The widest step between two radio buttons of a row, and of a column (points): options of a
/// row sit under one question across a page; a column's are lines apart.
const ROW_STEP: f64 = 260.0;
const COLUMN_STEP: f64 = 40.0;

/// A place with its label, before its kind is decided.
struct Named {
    rect: R,
    reason: SuggestionReason,
    label: Option<String>,
    side: Option<Side>,
}

/// The suggestions for `found`, top to bottom and left to right.
pub(crate) fn suggestions(
    found: Vec<Candidate>,
    chunks: &[Chunk],
    widgets: &[R],
    page: R,
    cancel: &CancelToken,
) -> Vec<FieldSuggestion> {
    let mut work = Work::new(cancel);
    let found = distinct(found, widgets, page, cancel);
    let leaders = leader_dots(&found, &mut work);
    let mut named: Vec<Named> = found
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !leaders.contains(i))
        .take_while(|_| !cancel.is_cancelled())
        .filter_map(|(_, c)| name(&c, chunks))
        .collect();
    named.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0).then(a.rect.x0.total_cmp(&b.rect.x0)));
    let groups = radio_groups(&named, chunks, &mut work);
    work.charge(named.len().saturating_mul(groups.len()));
    let mut out: Vec<FieldSuggestion> = Vec::with_capacity(named.len());
    for (i, n) in named.iter().enumerate() {
        let (kind, group, question) = match groups.iter().position(|g| g.members.contains(&i)) {
            Some(at) => (
                SuggestedKind::Radio,
                u32::try_from(at).ok(),
                groups.get(at).map(|g| g.question.clone()),
            ),
            None => (kind_of(n), None, None),
        };
        out.push(FieldSuggestion {
            kind,
            rect: n.rect.to_rect(),
            label: n.label.clone(),
            reason: n.reason,
            multiline: kind == SuggestedKind::Text && n.rect.h() >= MULTILINE,
            group,
            question,
        });
    }
    out
}

/// `found` without what a widget covers and without repeats: where two overlap, the one that
/// ranks first stays.
fn distinct(mut found: Vec<Candidate>, widgets: &[R], page: R, cancel: &CancelToken) -> Vec<Candidate> {
    found.retain(|c| {
        c.rect.finite()
            && c.rect.x1 > page.x0
            && c.rect.x0 < page.x1
            && c.rect.y1 > page.y0
            && c.rect.y0 < page.y1
            && !widgets.iter().any(|w| c.rect.overlap(w) > COVERED * c.rect.area())
    });
    found.sort_by(|a, b| {
        a.rank()
            .cmp(&b.rank())
            .then(a.rect.y0.total_cmp(&b.rect.y0))
            .then(a.rect.x0.total_cmp(&b.rect.x0))
    });
    let mut kept: Vec<Candidate> = Vec::new();
    for c in found {
        if kept.len() >= MAX_CANDIDATES || cancel.is_cancelled() {
            break;
        }
        let same = kept
            .iter()
            .any(|k| k.rect.overlap(&c.rect) > SAME * k.rect.area().min(c.rect.area()));
        if !same {
            kept.push(c);
        }
    }
    kept
}

/// The runs of dots that lead to another place on their line: the leaders of a form's lines
/// (`Cash ....... [ ]`), not blanks themselves.
fn leader_dots(found: &[Candidate], work: &mut Work<'_>) -> Vec<usize> {
    // Each dots run is compared with every place; past the budget the dots stay (more to reject,
    // never a place lost).
    work.charge(found.len().saturating_mul(found.len()));
    if !work.ok() {
        return Vec::new();
    }
    found
        .iter()
        .enumerate()
        .filter(|(_, c)| c.reason == SuggestionReason::Dots)
        .filter(|(_, c)| {
            found.iter().any(|o| {
                o.reason != SuggestionReason::Dots
                    && o.rect.x0 >= c.rect.x1 - LEADER_OVERLAP
                    && o.rect.x0 - c.rect.x1 <= LEADER_REACH
                    && o.rect.y_overlap_half(&c.rect)
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// The place with its label; `None` when it needs one and has none.
fn name(c: &Candidate, chunks: &[Chunk]) -> Option<Named> {
    let square = c.reason == SuggestionReason::SmallSquare;
    let (label, side) = match c.caption.as_deref().and_then(label::clean) {
        Some(caption) => (Some(caption), None),
        None => match label::find(&c.rect, square, chunks) {
            Some((text, side)) => (Some(text), Some(side)),
            None => (None, None),
        },
    };
    if label.is_none() && c.needs_label {
        return None;
    }
    // A long sentence over or under a line is a paragraph's, not a caption.
    let long = label.as_deref().is_some_and(|l| l.chars().count() > MAX_CAPTION);
    if long && c.needs_label && side != Some(Side::Left) {
        return None;
    }
    // Dots after a number are a table of contents, whose label would be the title.
    if c.reason == SuggestionReason::Dots && followed_by_text(&c.rect, chunks) {
        return None;
    }
    Some(Named {
        rect: c.rect,
        reason: c.reason,
        label,
        side,
    })
}

/// Whether text on the same line follows `rect` closely (the page number of a contents line).
fn followed_by_text(rect: &R, chunks: &[Chunk]) -> bool {
    band(chunks, rect.y0, rect.y1)
        .iter()
        .any(|c| c.kind == ChunkKind::Text && c.bounds.x0 >= rect.x1 - 1.0 && c.bounds.x0 - rect.x1 <= 40.0)
}

/// The words of a label, lower-cased.
fn words(label: &str) -> Vec<String> {
    label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The kind a place with this label and shape would make.
fn kind_of(n: &Named) -> SuggestedKind {
    if n.reason == SuggestionReason::SmallSquare {
        return SuggestedKind::CheckBox;
    }
    let words = n.label.as_deref().map(words).unwrap_or_default();
    let has = |w: &str| words.iter().any(|x| x == w);
    if has("signature") || has("signatures") || (has("sign") && has("here")) {
        SuggestedKind::Signature
    } else if has("date")
        || has("dob")
        || has("birthdate")
        || (has("birth") && !has("place"))
        || (has("mm") && has("dd"))
    {
        SuggestedKind::Date
    } else {
        SuggestedKind::Text
    }
}

/// A radio group: the small squares in it and the question over them.
struct Group {
    members: Vec<usize>,
    question: String,
}

/// Whether `text` is a question asking for one answer.
fn asks_one(text: &str) -> bool {
    let lower = text.to_lowercase();
    text.trim_end().ends_with('?')
        || [
            "select one",
            "choose one",
            "(one)",
            "one only",
            "only one",
            "pick one",
            "mark one",
            "check one",
        ]
        .iter()
        .any(|p| lower.contains(p))
}

/// Rows and columns of two or more labelled small squares with a question before or over
/// them: radio buttons.
fn radio_groups(named: &[Named], chunks: &[Chunk], work: &mut Work<'_>) -> Vec<Group> {
    let squares: Vec<usize> = named
        .iter()
        .enumerate()
        .filter(|(_, n)| n.reason == SuggestionReason::SmallSquare && n.label.is_some() && n.side == Some(Side::Right))
        .map(|(i, _)| i)
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut taken = vec![false; named.len()];
    for by_row in [true, false] {
        for &first in &squares {
            if taken.get(first).copied().unwrap_or(true) {
                continue;
            }
            work.charge(squares.len());
            if !work.ok() {
                return groups;
            }
            let run = line_of(named, &squares, &taken, first, by_row);
            if run.len() < 2 {
                continue;
            }
            let Some(question) = run
                .first()
                .and_then(|&i| named.get(i))
                .and_then(|n| question_for(&n.rect, chunks))
            else {
                continue;
            };
            // A yes/no pair is as often two check boxes: it takes a clearer sign to be one group.
            if run.len() < 3 && !question.explicit {
                continue;
            }
            for &i in &run {
                if let Some(t) = taken.get_mut(i) {
                    *t = true;
                }
            }
            groups.push(Group {
                members: run,
                question: question.text,
            });
        }
    }
    groups
}

/// The squares in line with `first` and after it: the same row (or column), each within a short
/// step of the one before.
fn line_of(named: &[Named], squares: &[usize], taken: &[bool], first: usize, by_row: bool) -> Vec<usize> {
    let Some(start) = named.get(first).map(|n| n.rect) else {
        return Vec::new();
    };
    let mut line: Vec<usize> = squares
        .iter()
        .copied()
        .filter(|&i| !taken.get(i).copied().unwrap_or(true))
        .filter(|&i| {
            named.get(i).is_some_and(|n| {
                if by_row {
                    near(n.rect.cy(), start.cy()) && n.rect.x0 >= start.x0 - 1.0
                } else {
                    near(n.rect.cx(), start.cx()) && n.rect.y0 >= start.y0 - 1.0
                }
            })
        })
        .collect();
    line.sort_by(|&a, &b| {
        let key = |i: usize| named.get(i).map_or(0.0, |n| if by_row { n.rect.x0 } else { n.rect.y0 });
        key(a).total_cmp(&key(b))
    });
    let step = if by_row { ROW_STEP } else { COLUMN_STEP };
    let mut run: Vec<usize> = Vec::new();
    let mut end = if by_row { start.x1 } else { start.y1 };
    for i in line {
        let Some(n) = named.get(i) else { continue };
        let (from, to) = if by_row {
            (n.rect.x0, n.rect.x1)
        } else {
            (n.rect.y0, n.rect.y1)
        };
        if run.is_empty() || from - end <= step {
            run.push(i);
            end = to;
        } else {
            break;
        }
    }
    run
}

/// A question over or before a group of squares.
struct Question {
    text: String,
    /// Whether it says to choose one ("select one"), not only ends in a question mark.
    explicit: bool,
}

/// The question before or over the first square of a row or column.
fn question_for(first: &R, chunks: &[Chunk]) -> Option<Question> {
    let (text, side) = label::find(first, false, chunks)?;
    let near = matches!(side, Side::Above | Side::Left);
    (near && asks_one(&text)).then(|| Question {
        explicit: text.to_lowercase().contains("one"),
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::{asks_one, words};

    #[test]
    fn a_question_mark_or_a_select_one_asks_for_one_answer() {
        assert!(asks_one("Filing status?"));
        assert!(asks_one("Pick one: "));
        assert!(!asks_one("Check all that apply:"));
    }

    #[test]
    fn words_are_lower_case_and_split_on_punctuation() {
        assert_eq!(words("Date (MM/DD/YYYY)"), ["date", "mm", "dd", "yyyy"]);
    }
}
