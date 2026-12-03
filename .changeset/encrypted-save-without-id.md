---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

Saving an edited file encrypted at revision 2, 3 or 4 that had no usable `/ID` no longer writes a file its own passwords can't open. The save keeps the encryption and writes the empty identifier the file's key was derived from. Importing comments no longer treats two empty identifiers as the same document: it compares file names instead.
