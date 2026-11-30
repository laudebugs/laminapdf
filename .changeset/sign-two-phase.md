---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Sign a document with a PAdES B-B signature, the key staying outside the library. A `sign` edit (`{ target, params }`) names a signature field, or makes a new one, and records that the document is to be signed: `target` is `{ kind: "field", field }` or `{ kind: "newField", page, rect, name }` (invisible when `rect` has no area), and `params` takes `claimedTime` (the time your clock gave, a PDF date), `reason`, `location`, `contact`, `subfilter` (`cadesDetached` for PAdES, or `pkcs7Detached`), `digest` and `reserve`.

`doc.prepareSignature(certificates)` then makes the signing revision and returns the bytes to sign (`toBeSigned`, with the `digestAlgorithm` and the `algorithm` the certificate's key calls for), and `doc.finishSignature(signature)` builds the signature from what a WebCrypto key, a smart card or a service made of them and returns the signed file, appended after the original bytes. ECDSA P-256, ECDSA P-384 and RSA certificates are read; an ECDSA value may be DER or the raw `r` and `s` WebCrypto returns.

New codes: `sign-field-signed`, `sign-placeholder-too-small` (its `data.needed` is the `reserve` to prepare again with), `sign-key-unsupported` (the certificate), `sign-signer-failed` (the signer failed or answered wrongly) and `sign-document-changed` (the document was edited between the two calls: it must not be). `params.level` follows the sub-filter when left out (`bb` for `cadesDetached`, `none` for `pkcs7Detached`, which is not PAdES) and a level that doesn't go with it fails; `reserve` is at most 1 MiB. Signing is a barrier: the undo history clears when the file is signed. The save planner refuses a signature that a certification at P1 or a field lock forbids.

In Rust, `laminapdf` gains the `Sign` op, `Document::prepare_signature`, `finish_signature` and `sign` (with a `Signer` such as `SoftwareSigner`), and the new `laminapdf-sign` crate holds the CMS builder.
