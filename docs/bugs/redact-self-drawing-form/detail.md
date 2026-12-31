# Redacting a form that draws itself left the marked text on the page

[Resolution](resolution.md).

## What we saw

The nightly's `redact` fuzz target failed on 2026-12-27 (run 52050123320): "Outer form line. is still on the page 1 times, was 1". `ApplyRedactions` reported success.

Only builds with `--cfg laminapdf_unstable_redaction` hold `ApplyRedactions`, so no released package or app was affected.

## How to reproduce

Give a page a form that shows text and draws itself a little higher up, mark the text, and apply. The fuzzer's minimised input is `fixtures/regressions/redact/crash-449d8b74…`; `a_form_that_draws_itself_outside_the_mark_is_refused` in `redaction_draw_graph.rs` builds the same shape.

## Cause

A reader skips a `Do` of a form it is already drawing, so the inner drawing shows nothing. Applying copies a marked form's content into the page. In the page the form is no longer "being drawn", so the copy's `Do` draws the original, with the marked text, and the original stays in the file because something draws it.

A form that drew itself under the mark was already refused, because each round copied it again until the depth ran out. When the inner drawing lay outside the mark, no later round looked at it. The same held for a form drawn again by a form it draws.
