---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
"@laminapdf/ui": patch
---

Stripping hidden content now removes text under a painted box (a failed redaction) the way applying a redaction does: the covered words leave a gap of 2 em whatever their length, the rest of the line moves up to it, and a box of the cover's colour is drawn over the gap, so the gap's width no longer tells how long the words were. Where the line can't be laid out again safely, the text is inside a form, or taking the cover away would show something that stays, the text still goes but its gap keeps its width, and the report lists it with the new kind `covered-text-width`.
