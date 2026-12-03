---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now mark text and areas for redaction, review the marks, and see exactly what applying them would take. Nothing is removed yet: applying marks comes in a later release.

- **Mark:** the new `markRedaction` edit (`MarkRedaction` in Rust) writes a `Redact` annotation over text quads or an area, with the box's fill, overlay text and repeat. `doc.markRedaction(page, lines)` and `doc.markRedactionArea(page, area)` build it from page-space boxes. A mark holds geometry and its look, never the text under it: it has no `contents`, `updateAnnot` refuses `contents` on one, and `addAnnot` refuses a `redact` spec (`invalid-op`).
- **Review:** accept or reject a mark with `setReviewState`, change its look with `updateAnnot` and a `redact` spec patch, delete it with `deleteAnnot`. `doc.redactionMarks()` lists the marks with their review state (`"toReview"`, `"accepted"`, `"rejected"`) and the text under each now; a mark another app made is to review.
- **What a mark takes:** `doc.redactionSelection(page, areas)` returns every glyph whose box meets a mark, the whole word of any glyph it takes part of, invisible (OCR) text within 1 point, each line's stretch with the fixed 2 em box applying will draw, the parts of an area that cover no text, and the terms to search other layers for.

Text extraction gives a Type 3 glyph its own box (`ink`), from its `d1` operator or from what its procedure draws. The new `word_spans`, `fold_for_matching` and `is_stopword` in `laminapdf-text` find word boundaries and compare terms the same way on every platform, with the Unicode tables pinned.
