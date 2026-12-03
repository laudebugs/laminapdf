---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now mark text and areas for redaction, review the marks, and see exactly what applying them would take. Nothing is removed yet: applying marks comes in a later release.

- **Mark:** the new `markRedaction` edit (`MarkRedaction` in Rust) writes a `Redact` annotation over text quads or an area, with the box's fill, overlay text and repeat. `doc.markRedaction(page, lines)` and `doc.markRedactionArea(page, area)` build it from page-space boxes. A mark holds geometry and its look, never the text under it: it has no `contents`; `updateAnnot` refuses `contents` or `subject` on one, `addReply` refuses to answer one, and `addAnnot` refuses a `redact` spec (`invalid-op`).
- **Review:** accept or reject a mark with `setReviewState`, change its look with `updateAnnot` and a `redact` spec patch, delete it with `deleteAnnot`. `doc.redactionMarks()` lists the marks with their review state (`"toReview"`, `"accepted"`, `"rejected"`) and the text under each now; a mark another app made is to review. Each mark also carries its own `stretches` and `warnings`.
- **What a mark takes:** `doc.redactionSelection(page, areas)` returns every glyph an area meets or a text mark crosses at the glyph's middle line or just above its baseline, the whole word of any glyph it takes part of, invisible (OCR) text within 1 point, each line's stretch with the fixed 2 em box applying will draw, the parts of an area that cover no text, and the terms to search other layers for. A page whose text can't all be placed (a font missing or not a font, a font that states no width for a visible character, a CMap that isn't bundled) carries the warning `"unreadable-text"`: treat its selection as incomplete. A mark another app grouped with a comment or made a reply is listed too.

Marks aren't comments: `doc.commentThreads()` leaves them out, and so do the Markdown export and the comment summary, which would repeat the text under a mark; XFDF and FDF exports carry a mark without its text. Flattening leaves marks alone (`flattenAnnots` refuses one, or a comment whose removal would take a mark with it, `invalid-op`), `deleteAnnot` refuses a comment that would take a mark with it, and importing comments never deletes a mark nor attaches a reply to one.

Text extraction gives a Type 3 glyph its own box (`ink`), from its `d1` operator joined with what its procedure draws, and says when it can't place a glyph (`unplaced`). The new `word_spans`, `fold_for_matching` and `is_stopword` in `laminapdf-text` find word boundaries and compare terms the same way on every platform, with the Unicode tables pinned.
