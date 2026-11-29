---
"@laminapdf/viewer": minor
---

An app whose document model runs outside the document worker, such as Lamina PDF's desktop app, can now search a document's pages the way the worker does. The new entry point `@laminapdf/viewer/find` exports `findPages`, which takes a page source (a page's glyphs, and a cache of searchable text) and returns each page's matches as quads with snippets, so a match lands on the same words in both.
