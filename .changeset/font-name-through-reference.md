---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
---

A font whose `/BaseFont` or `/Subtype` is written as a reference to a name object (the PDF format allows it) is read as that name. Before, a standard font such as Helvetica without `/Widths` was not recognised, so every character of its text had no width: the text's box was empty and, when edited, the page moved. The text editor also now tells a subset font written that way from a whole one, and still turns away a Type 3 font.
