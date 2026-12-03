---
"@laminapdf/viewer": patch
---

`client.commentThreads()` now takes `pages`, so an app can read one page's comment threads: `client.commentThreads({ pages: [0] })`.
