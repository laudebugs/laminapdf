---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

You can now remove a PDF's protection. `doc.removeEncryption()` (`RemoveEncryption` in Rust) writes the file in plain text when you next save it, as one revision with no encryption and nothing left of the encrypted bytes. Only the file's owner may do this: a file opened with its permissions password, or with an open password that allows everything. For a file opened with an open password that restricts anything, pass the permissions password to `doc.authenticateOwner(password)` first; it is checked against the file and not kept. `doc.removesEncryption()` says whether a removal waits for the next save.

The same check now holds when you change the passwords or limits of an encrypted file with `doc.setEncryption(…)`, and when you save with `removeEncryption: true`. Without the right, each fails with the new code `owner-password-required`. Removing the protection of a file that isn't encrypted fails with `not-encrypted`.
