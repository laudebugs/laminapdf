---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

A page mark whose text differs from page to page (a Bates number, a header with `{page}`) set in a font you give by its bytes now embeds that font once for the whole mark, as one subset of the glyphs every page uses. It embedded one subset for each distinct text, so a 10,000-page Bates run wrote 10,000.
