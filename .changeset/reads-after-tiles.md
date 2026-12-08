---
"@laminapdf/viewer": minor
---

A page you edit now draws before Edit mode reads it again. The viewer client's `addedObjects`, `contentObjects`, `textRuns` and `pathDetails` wait for the visible tiles, take `{ urgent: true }` for a read a person waits on, and run once when the same read is asked again before the next change. The `laminapdf` crate interprets a page once between edits for `content_objects`, `text_runs`, `path_details`, `hit_test` and `plan_edit_text`, through the new `PageReading`.
