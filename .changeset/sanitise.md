---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now remove what a PDF hides before you share it. `doc.sanitise()` (`Sanitise` in Rust) takes out the file's metadata, attachments, scripts and other active content, and comments, or only the categories you name: `doc.sanitise(["metadata", "active-content"])`. Each category also has its own edit, `stripMetadata`, `stripAttachments`, `stripActiveContent` and `stripAnnotations`, which you apply with `doc.apply(…)`. The next save rewrites the whole file, so no earlier revision or orphaned object keeps what was removed, and a protected file stays protected. On a signed file the rewrite invalidates every signature, so the save refuses with `would-invalidate-signatures` unless you allow that.

The edit's result has a new `sanitised` report (`laminapdf.sanitise/1`). It lists every removed item by the object number `laminapdf reveal` shows, names the categories it kept, and warns about what else changed: form fields that lose their formatting scripts, an XFA-only form that won't show as before, a PDF/A or PDF/UA claim that went with the metadata, redaction marks never applied, which it keeps (decided by the owner in #907), and hidden content, which it can't remove yet. Each warning has a code of its own. Undo puts back what a sanitise removed. A sanitise that found nothing to remove leaves no step to undo but still asks the next save to rewrite the file: `doc.rewriteRequested()` says so and `doc.cancelRewrite()` drops it.

After its removals the edit checks the document again. If anything it should have removed is still there, it fails with the new code `sanitise-incomplete` and changes nothing. Removing hidden layers, content outside the page and hidden text comes in a later release.
