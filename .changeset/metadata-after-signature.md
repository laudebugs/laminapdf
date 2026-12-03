---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Metadata written after a signature no longer reads as suspicious. A revision that changes only the document information, the XMP metadata or the catalog's `/Version` now gives `modifications` the status `permittedLtv`, at every certification level, as pyHanko does. Each such change is listed with the reason `metadataChanged` and the class `permittedLtv`, where it was `other` before, so a pyHanko archival update or a second signature that rewrites the document information leaves the earlier signatures unflagged. A revision with any other change is still judged by that change. Only the document information dictionary and the XMP stream count: a new object either of them names, either of them pointing at something on the page, a `/Version` that is lowered, removed or not a version, and an XMP stream whose bytes are not as written or deflated once (an identity crypt filter first is allowed) are still `other`. Lamina's own saves still leave the metadata alone under a certification.
