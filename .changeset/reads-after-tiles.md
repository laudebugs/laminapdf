---
"@laminapdf/viewer": minor
---

A page you edit now draws before an editor's reads of it. The viewer client's `addedObjects`, `contentObjects`, `textRuns` and `pathDetails` wait for the visible tiles, and run once when the same read is asked again before the next change. **Breaking:** they take `PageReadOptions` (`{ signal, urgent }`) in place of `ViewerCallOptions`, so they no longer take a `priority`: pass `{ urgent: true }` for a read a person waits on, which runs before the tiles. `PRIORITY` gains `read`, between `prefetch` and `visible`, and the levels above it move up by one. The `laminapdf` crate interprets a page once between edits for `content_objects`, `text_runs`, `path_details`, `hit_test` and `plan_edit_text`, through the new `PageReading`.
