# `sign-field-signed`

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `Sign` op named a signature field that already holds a signature, so nothing was changed.

## Why

A signature field holds one signature (ISO 32000-2 §12.7.5.5). Writing a second into it would replace the first, and the first signature's bytes would no longer be the file's: it would stop validating, and nothing would say why.

## How to fix

Sign into another signature field, or name a new one (`SignTarget::NewField`). A document can hold any number of signatures, each in its own field, each one appended after the last.

## Example

```rust
let field = doc.form()?.fields.into_iter().find(|f| f.signed);
// A Sign op for that field fails with sign-field-signed.
```

## Data fields

None. The `location` is the field's `object` and `id`.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/ongoing/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [E10 plan §2.2](../plans/editor/e10-signatures.md#22-the-signing-op-f03-f05-f06-f08): the signing op
