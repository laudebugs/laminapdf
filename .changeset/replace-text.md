---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

`doc.content.replaceText(edits)` replaces the text of many matches, on any pages, in one step and one undo (the `replaceText` op). Each edit names a page, the glyphs a match covers and its new text; matches in one object may differ in length. It is all or nothing, so `doc.content.planReplaceText(edits)` says first which matches can't be replaced (a font that lacks a glyph, a run that can't be edited): send the others.
