# Resolution: refuse to copy a form that draws itself

[Diagnosis](detail.md).

## The fix

Before copying a form, applying walks what the form draws (`draws_itself` in [`graph.rs`](../../../crates/laminapdf-ops/src/redaction/apply/graph.rs), the draw graph's own walk: forms, Type 3 glyphs, patterns and soft-mask groups). If the walk comes back to the form, applying fails with `redaction-incomplete`, "a mark reaches into a form that can't be copied", and the document is unchanged.

Dropping the inner `Do` from the copy would also remove the text, but readers differ in how deep they follow such a form, so the copy couldn't be sure of showing what the page showed. The plan refuses what can't be copied faithfully.

## Tests

- [`redaction_draw_graph.rs`](../../../crates/laminapdf-ops/tests/redaction_draw_graph.rs): a form that draws itself under the mark, outside it, and through another form. All three applied, or gave another reason, before the fix.
- [`redact_regressions.rs`](../../../crates/laminapdf-ops/tests/redact_regressions.rs) replays the fuzzer's input.
