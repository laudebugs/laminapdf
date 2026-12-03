---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now export chosen comments, see each page's section in Markdown and tell which comments are hidden.

- **Export chosen comments:** `doc.exportAnnotations({ format, ids })` (`ExportCommentsOptions::ids` in Rust) writes those comments, each with its replies, as XFDF, FDF or Markdown.
- **Section titles in Markdown:** page headings now carry the section's title from the document's bookmarks, as in `## Page 3 · Repairs backlog`. Update any code that expects a heading to hold only the page number.
- **Hidden comments:** each thread of `doc.commentThreads()` has a new `hidden` field. It is `true` for a comment that doesn't show on screen, and flattening for the screen leaves such a comment in place.
