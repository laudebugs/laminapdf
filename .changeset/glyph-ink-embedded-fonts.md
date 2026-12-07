---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
---

Text extraction now reads the box around each glyph's outline for embedded TrueType and OpenType fonts, so a glyph whose ink reaches past its advance (an italic overhang, an accent) is known to extend that far.
