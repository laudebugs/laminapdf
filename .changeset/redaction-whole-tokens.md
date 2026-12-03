---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

A redaction mark that covers part of an email address, a phone number or a hyphenated name now takes all of it: `doc.redactionSelection` and `doc.redactionMarks` widen a mark to the whole run of characters between spaces, so `@example.com`, `555-` or `Jo-` no longer stay beside a removed part. In scripts written without spaces a mark still takes only the characters it meets. The preview shows the wider selection.

Two error codes are new, for applying redactions in a later release: `redaction-mark-missing` (a mark to apply is gone or isn't a redaction mark) and `redaction-incomplete` (a marked page holds something applying can't yet remove safely, so nothing was removed).
