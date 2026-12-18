---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
---

A redaction mark now takes a glyph whose ink it meets even where the glyph's advance box misses it, in every font Lamina PDF reads: the standard 14 fonts written by name, and embedded Type 1 and bare CFF programs, as well as TrueType and OpenType. An italic `f` that leans past its neighbour, or an accent above a capital, no longer stays on the page when a mark touches only that part of it.
