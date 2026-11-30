---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

Undo and redo after a save restore every value they recorded. A save writes a whole number as an integer and the rebase reads it back as one, and it sets a stream's `/Length`, so an undo found the recorded values "changed since" and undid only part of a change, such as a field's move.
