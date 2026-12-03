---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

A comment export can now take the comments you choose: `doc.exportAnnotations({ format, ids })` (`ExportCommentsOptions::ids` in Rust) writes those comments, each with its replies, as XFDF, FDF or Markdown. Markdown's page headings now carry the section's title from the document's bookmarks, as in `## Page 3 · Repairs backlog`, so code that matched a heading of just the page number needs to allow for it. Each thread of `doc.commentThreads()` has a new `hidden` field: `true` for a comment that doesn't show on screen, which flattening for the screen leaves where it is.
