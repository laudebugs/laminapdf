---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

Two error codes are new, for applying redactions in a later release: `redaction-mark-missing` (a mark to apply is gone or isn't a redaction mark) and `redaction-incomplete` (a marked page holds something applying can't yet remove safely, so nothing was removed). In Rust, text extraction now gives each glyph its `width` (`laminapdf_text::Glyph::width`), the displacement its font states for it.
