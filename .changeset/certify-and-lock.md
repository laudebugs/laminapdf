---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Certify a document and lock its fields when signing. The `sign` edit's `params` take `certify` (`"noChanges"`, `"formFill"` or `"annotate"`, DocMDP levels 1 to 3) and `lock` (`{ action: "all" | "include" | "exclude", fields }`, FieldMDP). A certification must be the first signature: on a file that holds one, applying the edit fails with the new code `sign-certify-not-first`, and `doc.wouldViolate(edit)` reports a `certifyNotFirst` restriction for each signature. A signature field that already holds a `/Lock` locks the same fields when signed, and a lock's `permission` (`/P`) limits later changes even for an approval signature; when the signature certifies, the stricter of `certify` and that permission is the level, and seed values (`/SV /MDP`) that ask for another level are refused. A lock that disagrees with the field's is refused with `invalid-op`.

`doc.plan().docMdp` reads the level back, and `doc.wouldViolate` names the level or the lock a later edit would break.

In Rust, `SignParams` gains `certify` (the new `DocMdpLevel`) and `lock`, and `Restriction` gains `CertifyNotFirst`.
