---
"@laminapdf/viewer": patch
---

A file opened from a web address is now refused with the error `not-pdf` unless `%PDF-` appears in its first 1,024 bytes. `data.reason` says `web-page` when the server sent HTML, which is not downloaded, and `no-header` otherwise. Local files keep their tolerance.

When the browser blocks a ranged request (a site that refuses the permission check a `Range` header needs, or doesn't expose `Content-Range`), the viewer now tries once more with a plain download, which has the same checks and the same size cap.
