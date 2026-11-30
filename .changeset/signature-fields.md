---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Create signature fields. A `createField` edit with `kind: { type: "signature" }` makes an unsigned signature field for a later signer: visible, with an empty box, or invisible, with a widget of no size. The kind takes a `lock` (`all`, `include` or `exclude`, with the field names, and a certifying `permission`) that the field's signing will apply, and `seed` values (the handler, sub-filters, reasons and `mdp` the signer may use, and which are `required`).

An `updateFieldDef` edit sets, changes or removes them (`null`), and the form field read back has `lock` and `seed` in the same shape. The first signature field sets the form's `SignaturesExist` flag.

The save planner treats a new invisible signature field at the root of the form as signing a certified file allows (P2 and P3), and a visible one as any other new field. In the Rust library the kind is `FieldSpec::Signature { lock, seed }` with `LockSpec` and `SeedValue`, and `TerminalField` has `lock` and `seed`.
