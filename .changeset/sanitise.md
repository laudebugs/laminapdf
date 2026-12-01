---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now remove what a PDF hides before you share it. `doc.sanitise()` (`Sanitise` in Rust) takes out the file's metadata, attachments, scripts and other active content, and comments, or only the categories you name: `doc.sanitise(["metadata", "active-content"])`. Each category also has its own edit, `stripMetadata`, `stripAttachments`, `stripActiveContent` and `stripAnnotations`, which you apply with `doc.apply(…)`. The next save rewrites the whole file, so no earlier revision or orphaned object keeps what was removed, and a protected file stays protected. On a signed file, the save refuses with `would-invalidate-signatures` unless you allow the signatures to go.

The edit's result has a new `sanitised` report (`laminapdf.sanitise/1`). It lists every removed item by the object number `laminapdf reveal` shows, names the categories it kept, and warns about what else changed: form fields that lose their formatting scripts, an XFA-only form that won't show as before, a PDF/A or PDF/UA claim that went with the metadata, and redaction marks never applied, which it keeps (decided by the owner in #907). Undo puts everything back.

After its removals the edit checks the document again. If anything it should have removed is still there, it fails with the new code `sanitise-incomplete` and changes nothing. Removing hidden layers and content outside the page comes in a later release.
