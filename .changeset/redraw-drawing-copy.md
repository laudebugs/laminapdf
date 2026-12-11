---
"@laminapdf/wasm": minor
"@laminapdf/sdk": minor
"@laminapdf/viewer": patch
---

The first edit to a large file now redraws as fast as later ones. After each edit the viewer writes a copy of the unsaved changes for PDFium to draw. That copy went through the same steps as a real save, including a hash of the whole file for its ID, so the first edit to a 100 MB file waited 412 ms for its copy. The viewer now writes the copy with the new `Document.drawCopy`, which gives PDFium the same pages but skips what only a saved file needs: the signature checks, the save-time stamp and the file's hash. That copy now takes under a millisecond. A save writes exactly what it did before.
