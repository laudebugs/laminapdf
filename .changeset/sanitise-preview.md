---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
"@laminapdf/viewer": minor
---

`doc.previewSanitise(categories)` says what a sanitise of those categories would remove, item by item, without removing anything: it returns the same `SanitiseReport` that `doc.sanitise()` would, while the document keeps no change, no step to undo and no rewrite request. Use it to show what a file holds before the person chooses what goes. Hidden content needs the extract or text module, as for `sanitise`. The viewer's worker client has it too, as `client.previewSanitise(categories)`, which moves the document to its extract-module copy when hidden content is asked for.
