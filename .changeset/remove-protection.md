---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

**Behaviour change:** saving with `removeEncryption: true` now needs the right to remove the protection. It used to work for anyone who could open the file. It now fails with the new code `owner-password-required` when the file was opened with an open password that restricts anything, the empty one included, and `doc.plan(…)` reports the same refusal. Give the permissions password with `doc.authenticateOwner(password)` first, or open the file with it.

**Behaviour change:** copying pages out of such a file into any other document is held to the same check (proposed, pending the owner's decision in #900). The other document's own protection isn't looked at. These calls now need the file to allow copying, or its permissions password, and fail with `owner-password-required` otherwise:

- `doc.extractPages(…)`, `doc.exportRanges(…)` and `doc.split(…)`;
- `Document.merge(…)`, `doc.mergeDocuments(…)`, `doc.insertPagesFrom(…)` and `doc.replacePages(…)`, for each source, including the file's own bytes added as a source;
- placing a page of a PDF with `addContentObject`. A blob can't take the permissions password, so open that PDF, give its permissions password and extract the page, then place the extracted page.

`doc.addSource(bytes, password)` with the permissions password lifts the limit of a source first added with its open password. `doc.commentSummary(…)` lists such a file's comments without drawing its pages, with the warning `summary-page-not-drawn` (`copying-not-allowed`).

You can now remove a PDF's protection. `doc.removeEncryption()` (`RemoveEncryption` in Rust) writes the file in plain text when you next save it, as one revision with no encryption and nothing left of the encrypted bytes. Only the file's owner may do this: a file opened with its permissions password, or with an open password that allows everything. The same goes for `doc.setEncryption(…)` on a file that is already encrypted. `doc.authenticateOwner(password)` checks the permissions password against the file, tries its NFKC form as `Document.open` does, and keeps neither. `doc.removesEncryption()` says whether a removal waits for the next save. Removing the protection of a file that isn't encrypted fails with `not-encrypted`.
