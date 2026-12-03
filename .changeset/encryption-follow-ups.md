---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
"@laminapdf/viewer": patch
---

Password-protected files now work in three places where they failed.

- **Place a page of a protected PDF:** call `doc.addSource(bytes, { password })` (`add_source` in Rust), then use the ID it returns as the `blob` of a `form` object in `doc.content.add`. The permissions password lifts a limit on copying. The password stays out of the edit and out of the saved file.
- **Comment summary in the viewer:** `client.commentSummary()` now summarises a file that needs a password, and draws its pages once `authenticateOwner` has lifted a limit on copying.
- **Form data import in the viewer:** `client.planFormImport()` now works on a file that needs a password.
