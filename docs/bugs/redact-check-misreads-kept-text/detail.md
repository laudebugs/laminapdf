# The redact fuzz check counted kept text as a redacted word

[Resolution](resolution.md). Issue [#1109](https://github.com/laudebugs/laminapdf/issues/1109).

## What we saw

The `redact` fuzz target failed twice, both times on its own check, not in the engine:

- The fuzz smoke job (run 48686661188, 2026-12-11): "klmn is still on the page 1 times, was 1", on a page whose font maps a–z to Hebrew through a ToUnicode CMap, with wide word spacing.
- The nightly (run 48613312685, 2026-12-10): a stretch of eight U+FFFD characters still on the page, on a tagged page whose CID font maps some glyphs to no text.

## How to reproduce

Run `crates/laminapdf-ops/tests/redact_regressions.rs` (with `--cfg laminapdf_unstable_redaction`) over the two inputs, `fixtures/regressions/redact/crash-18289955…` and `crash-3776f6b0…`, before the fix.

## Cause

The check counts each selected stretch on the page before and after the redaction, and fails if the count didn't drop. It read the page with every space dropped (`compact`), because a selection spells the gaps between words and a page's glyphs often don't.

1. **Kept words joined up.** The redaction removed "klmn" and, as the E12 plan §3.2 decides (#966), moved the line's kept words together. With the spaces dropped, the kept "klm" and the next line's "nop" spelled "klmn" again.
2. **Unmapped glyphs read alike.** Every glyph its font maps to no text reads as U+FFFD, so the kept unmapped glyphs matched the removed ones.
