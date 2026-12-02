---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

`setTextStyle` with `italic: true` now works on a run whose font has no italic face to pick (an embedded subset, a TrueType font). It used to be refused with `invalid-op`. The run is drawn sheared by 12 degrees about its baseline, with the font and the glyph widths as they were; a font whose name already says italic or oblique is left alone. The text object's line moves after the run are written as the line matrices they make, and a run with a text rise is refused with `content-not-editable`. `bold: false` and `italic: false` on such a font are still refused.
