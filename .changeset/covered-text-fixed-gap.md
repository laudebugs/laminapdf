---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
"@laminapdf/ui": patch
---

Stripping hidden content now removes text under a painted box (a failed redaction) the way applying a redaction does, so the gap it leaves no longer tells how long the words were. The covered words leave a 2 em gap whatever their length, the rest of the line moves up to it, and a box of the cover's colour fills the gap. Sometimes the line can't be laid out again safely, the text is inside a form, or taking the cover away would show something that stays. The text still goes then, but its gap keeps its width, and the report lists it with the new kind `covered-text-width`.
