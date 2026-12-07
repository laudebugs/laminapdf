---
"@laminapdf/wasm": patch
"@laminapdf/sdk": patch
---

A dictionary with many keys now reads in time that grows with its size, not with its size squared. Reading a dictionary used to compare each key with every key read before it. A single 1.3 MB dictionary of 100,000 keys took 17 seconds, and a file of a few megabytes with one such dictionary could stall any read of that object. The same dictionary now reads in 49 ms.
