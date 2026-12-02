---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
"@laminapdf/viewer": minor
---

`doc.cancelEncryption()` drops a `setEncryption` or `removeEncryption` waiting for the next save, which undo doesn't reach. The viewer now edits password-protected files: its worker keeps the passwords while the document is open, to draw the edits and to open the copies it reads from, and a protect or a removal is a step of its own that undo takes back. `documentSecurity(client)` says how the open document is protected, whether it asks for a password and what its limits forbid; `authenticateOwner(client, password)` gives its permissions password; `signatureNames(client, fields)` names the signatures a rewrite would remove. A file's limits now gate Edit mode, Organise's page changes and Fill & Sign as they gated Comment mode, and a source's preview says when its limits forbid copying its pages (`copyLimited`).
