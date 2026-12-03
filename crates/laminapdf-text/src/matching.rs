//! Words and terms for matching text the same way everywhere (E12 plan §3.1, §4): where words
//! start and end (UAX #29, ICU4X's rules for scripts written with spaces), which scripts are
//! written without spaces, and a folded form that compares text whatever its compatibility
//! characters, case and spacing.
//!
//! The Unicode tables are pinned: `icu_segmenter` and `icu_normalizer` at an exact version in
//! the workspace manifest, and case mapping by the pinned toolchain's standard library, so a
//! term matches the same text on every platform and in WebAssembly.

use std::ops::Range;

use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::Script;
use icu_segmenter::WordSegmenter;
use icu_segmenter::options::WordBreakInvariantOptions;

/// One stretch of text between two word boundaries.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WordSpan {
    /// Its bytes in the text.
    pub range: Range<usize>,
    /// Whether it is a word (letters, numbers, ideographs), not spaces or punctuation.
    pub word_like: bool,
    /// Whether it is in a script written without spaces between words (Han, Hiragana,
    /// Katakana, Thai, Lao, Khmer, Myanmar), whose word boundaries the rules here don't find.
    pub spaceless: bool,
}

/// The word boundaries of `text` (UAX #29), each stretch between two of them in order.
///
/// ```
/// let spans = laminapdf_text::word_spans("Mr John-Smith, 42");
/// let words: Vec<&str> = spans.iter().filter(|s| s.word_like).map(|s| &"Mr John-Smith, 42"[s.range.clone()]).collect();
/// assert_eq!(words, ["Mr", "John", "Smith", "42"]);
/// ```
///
/// Added in 0.9.0.
#[must_use]
pub fn word_spans(text: &str) -> Vec<WordSpan> {
    let segmenter = WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default());
    let mut spans = Vec::new();
    let mut breaks = segmenter.segment_str(text);
    let mut start = 0;
    while let Some(end) = breaks.next() {
        if end > start {
            let range = start..end;
            let slice = text.get(range.clone()).unwrap_or_default();
            spans.push(WordSpan {
                word_like: breaks.is_word_like(),
                spaceless: slice.chars().any(is_spaceless),
                range,
            });
        }
        start = end;
    }
    spans
}

/// Whether `c` is in a script written without spaces between words.
fn is_spaceless(c: char) -> bool {
    let script = CodePointMapData::<Script>::new().get(c);
    [
        Script::Han,
        Script::Hiragana,
        Script::Katakana,
        Script::Thai,
        Script::Lao,
        Script::Khmer,
        Script::Myanmar,
    ]
    .contains(&script)
}

/// `text` folded for matching: compatibility characters decomposed and recomposed (NFKC),
/// lower case, and every run of white space one space, trimmed. Two texts a reader can't tell
/// apart by their letters fold the same: `"ＪＯＨＮ  Smith"` and `"john smith"`.
///
/// ```
/// assert_eq!(laminapdf_text::fold_for_matching("ＪＯＨＮ\u{a0} Smith "), "john smith");
/// ```
///
/// Added in 0.9.0.
#[must_use]
pub fn fold_for_matching(text: &str) -> String {
    let nfkc = ComposingNormalizerBorrowed::new_nfkc();
    let lower = nfkc.normalize(text).to_lowercase();
    let folded = nfkc.normalize(&lower);
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether the folded `word` is a common English word that shouldn't become a term by itself
/// (E12 plan §4): only words of four letters or more are offered, so the list holds those.
/// Other languages have no list yet, so no word of theirs counts as one.
///
/// ```
/// assert!(laminapdf_text::is_stopword("would", None));
/// assert!(!laminapdf_text::is_stopword("osei", Some("en-GB")));
/// ```
///
/// Added in 0.9.0.
#[must_use]
pub fn is_stopword(word: &str, language: Option<&str>) -> bool {
    let english = language.is_none_or(|l| {
        let l = l.to_ascii_lowercase();
        l == "en" || l.starts_with("en-")
    });
    english && STOPWORDS_EN.binary_search(&word).is_ok()
}

/// Common English words of four letters or more, sorted.
const STOPWORDS_EN: &[&str] = &[
    "about",
    "above",
    "after",
    "again",
    "against",
    "also",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "came",
    "come",
    "could",
    "does",
    "doing",
    "down",
    "during",
    "each",
    "even",
    "every",
    "from",
    "further",
    "have",
    "having",
    "here",
    "hers",
    "herself",
    "himself",
    "home",
    "into",
    "itself",
    "just",
    "like",
    "made",
    "make",
    "many",
    "more",
    "most",
    "much",
    "must",
    "myself",
    "never",
    "next",
    "once",
    "only",
    "other",
    "ought",
    "ours",
    "ourselves",
    "over",
    "said",
    "same",
    "shall",
    "should",
    "since",
    "some",
    "such",
    "than",
    "that",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "under",
    "until",
    "upon",
    "very",
    "want",
    "were",
    "what",
    "when",
    "where",
    "whether",
    "which",
    "while",
    "whom",
    "whose",
    "will",
    "with",
    "within",
    "without",
    "would",
    "your",
    "yours",
    "yourself",
    "yourselves",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stopwords_are_sorted_folded_and_four_letters_or_more() {
        assert!(STOPWORDS_EN.is_sorted());
        assert!(
            STOPWORDS_EN
                .iter()
                .all(|w| w.chars().count() >= 4 && fold_for_matching(w) == *w)
        );
    }

    #[test]
    fn a_han_name_is_one_spaceless_stretch() {
        let spans = word_spans("王小明 Smith");
        assert_eq!(
            spans.iter().map(|s| (s.word_like, s.spaceless)).collect::<Vec<_>>(),
            [(true, true), (false, false), (true, false)]
        );
    }

    #[test]
    fn apostrophes_and_decimals_stay_inside_words() {
        let text = "O'Neil paid 3.14";
        let words: Vec<&str> = word_spans(text)
            .into_iter()
            .filter(|s| s.word_like)
            .map(|s| &text[s.range])
            .collect();
        assert_eq!(words, ["O'Neil", "paid", "3.14"]);
    }

    #[test]
    fn ligatures_and_wide_letters_fold_to_plain_ones() {
        assert_eq!(fold_for_matching("Ｏﬃce\tΣΊΣΥΦΟΣ"), "office σίσυφος");
    }
}
