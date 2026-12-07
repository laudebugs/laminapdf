---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
---

A dictionary with many keys now reads in time that grows with its size, not with its size squared. Before, each key was checked against every key before it, so a single 1.3 MB dictionary of 100,000 keys took 17 seconds to read, and a file of a few megabytes with one such dictionary could stall any read of that object. Dictionaries of 32 keys or more now keep an index of their keys.
