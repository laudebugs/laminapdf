---
"@laminapdf/wasm": minor
"@laminapdf/sdk": minor
"@laminapdf/viewer": minor
---

A watermark or background that shows a picture now keeps the picture's file in the PDF, and `content.pageMarkPicture(index, id)` reads it back. Editing a picture watermark in a reopened file shows its picture and keeps it, where before the dialog asked for the picture again.
