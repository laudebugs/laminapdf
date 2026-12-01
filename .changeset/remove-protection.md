---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

**Behaviour change:** removing or changing the protection of an encrypted file now needs the right to do it. `removeEncryption: true` and `doc.setEncryption(…)` on a file that is already encrypted used to work for anyone who could open the file. They now fail with the new code `owner-password-required` when it was opened with an open password that restricts anything, the empty one included. `doc.plan(…)` reports the same refusal. Give the permissions password with `doc.authenticateOwner(password)` first, or open the file with it.

You can now remove a PDF's protection. `doc.removeEncryption()` (`RemoveEncryption` in Rust) writes the file in plain text when you next save it, as one revision with no encryption and nothing left of the encrypted bytes. Only the file's owner may do this: a file opened with its permissions password, or with an open password that allows everything. `doc.authenticateOwner(password)` checks the permissions password against the file, tries its NFKC form as `Document.open` does, and keeps neither. `doc.removesEncryption()` says whether a removal waits for the next save. Removing the protection of a file that isn't encrypted fails with `not-encrypted`.
