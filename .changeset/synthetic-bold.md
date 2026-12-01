---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

`setTextStyle` with `bold: true` now works on a run whose font has no bold face to pick (an embedded subset, a TrueType font). It used to be refused with `invalid-op`. The run's glyphs are drawn filled and stroked with a thin line in their colour, and the font stays as it was. A font whose name already says bold is left alone. `italic` is still refused for such a font: a synthetic slant needs the text matrix at the run, which is tracked in #845.
