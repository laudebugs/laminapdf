# Resolution: the redact check compares words, and skips unmapped glyphs

[Diagnosis](detail.md).

## The fix

[`redact_fuzz_entry.rs`](../../../crates/laminapdf-ops/tests/common/redact_fuzz_entry.rs):

- **Words.** The page and each stretch are split into words where a glyph is white space. A stretch's first word must end a page word and its last begin one (a selection can start or stop inside a word), and the words between must match whole. So two kept words never join up to spell a removed one.
- **Pages that spell no gaps.** A page that places its words apart has no space glyphs, so a stretch of several words isn't found on it word by word. When the page before the redaction doesn't hold the stretch word by word, the check counts it on both pages with their spaces dropped, as before. The way is chosen from the page before alone: on the page after, kept words moved together can spell the stretch with no space, so a word-by-word miss there must not switch to the spaceless text.
- **Unmapped glyphs.** A stretch with a U+FFFD in it isn't judged, since its count can't tell removed glyphs from kept ones.

The redaction engine is unchanged; both failures were the check's.

## Tests

[`redact_regressions.rs`](../../../crates/laminapdf-ops/tests/redact_regressions.rs):

- `kept_words_moved_together_should_not_spell_a_removed_one` and `a_stretch_of_unmapped_glyphs_should_not_be_judged` replay the two inputs, which failed the old check.
- `a_stretch_of_words_should_be_found_on_a_page_that_spells_no_gaps` counts a two-word stretch on a page with no spaces, and fails without the fallback. `kept_words_moved_together_should_not_spell_a_removed_stretch_of_words` checks that a page which spaced its words stays read word by word after the redaction, where the kept words have joined up.
- With the page after the redaction replaced by the page before, the check still fails on the redaction fixtures, so it still catches text left on the page.

`.gitattributes` keeps `fixtures/regressions/` byte for byte (`-text`): one input holds CRLF, which git would otherwise convert, and the file would no longer match its hash.
