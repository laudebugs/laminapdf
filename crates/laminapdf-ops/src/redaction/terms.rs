//! The terms a selection suggests for scrubbing the document's other layers (E12 plan §4):
//! each stretch's whole text, ticked, and its single words of four letters or more that aren't
//! stopwords, offered unticked, so "the" or "will" never becomes a term by accident.

use laminapdf_text::{fold_for_matching, is_stopword, word_spans};

/// Which kind of term.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TermKind {
    /// The whole text a stretch removes from one line.
    Stretch,
    /// One word of a stretch.
    Word,
}

/// A term the selection suggests.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RedactTerm {
    /// The text as the page shows it, white space collapsed.
    pub text: String,
    /// The text folded for matching ([`laminapdf_text::fold_for_matching`]): two terms with the
    /// same folded text are one.
    pub folded: String,
    /// A stretch or a word.
    pub kind: TermKind,
    /// Whether it is ticked to start with: stretches are, words aren't.
    pub ticked: bool,
}

/// The shortest word offered on its own, in characters.
const MIN_WORD: usize = 4;

/// The terms of `stretches`, each folded text once, stretches first.
pub(super) fn terms<'a>(stretches: impl Iterator<Item = &'a str> + Clone, language: Option<&str>) -> Vec<RedactTerm> {
    let mut out: Vec<RedactTerm> = Vec::new();
    let mut push = |text: &str, kind: TermKind| {
        let folded = fold_for_matching(text);
        if folded.is_empty() || out.iter().any(|t| t.folded == folded) {
            return;
        }
        let ticked = kind == TermKind::Stretch;
        out.push(RedactTerm {
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            folded,
            kind,
            ticked,
        });
    };
    for stretch in stretches.clone() {
        push(stretch, TermKind::Stretch);
    }
    for stretch in stretches {
        for span in word_spans(stretch) {
            let Some(word) = stretch.get(span.range) else { continue };
            let folded = fold_for_matching(word);
            if span.word_like && folded.chars().count() >= MIN_WORD && !is_stopword(&folded, language) {
                push(word, TermKind::Word);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(stretches: &[&str]) -> Vec<(String, TermKind, bool)> {
        terms(stretches.iter().copied(), Some("en"))
            .into_iter()
            .map(|t| (t.text, t.kind, t.ticked))
            .collect()
    }

    #[test]
    fn a_stretch_is_ticked_and_its_long_words_are_offered_unticked() {
        assert_eq!(
            summary(&["Joan Whitfield, case lead"]),
            [
                ("Joan Whitfield, case lead".to_owned(), TermKind::Stretch, true),
                ("Joan".to_owned(), TermKind::Word, false),
                ("Whitfield".to_owned(), TermKind::Word, false),
                ("case".to_owned(), TermKind::Word, false),
                ("lead".to_owned(), TermKind::Word, false),
            ]
        );
    }

    #[test]
    fn stopwords_and_short_words_are_not_offered() {
        assert_eq!(
            summary(&["he would see Osei"]),
            [
                ("he would see Osei".to_owned(), TermKind::Stretch, true),
                ("Osei".to_owned(), TermKind::Word, false),
            ]
        );
    }

    #[test]
    fn the_same_term_in_another_case_or_width_is_one_term() {
        assert_eq!(summary(&["SMITH", "smith", "ｓｍｉｔｈ"]).len(), 1);
    }
}
