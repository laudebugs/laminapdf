---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

Undo and redo after a save restore every value they recorded. A save writes a number as the file holds it (a whole real as an integer, a real to six decimals) and sets a stream's `/Length`, and the rebase reads them back, so an undo found the recorded values "changed since" and undid only part of a change, such as a field's move or a fractional drag. Values are now compared as written, `/Length` is never a key to undo, and a real edit made since is still left alone.
