---
title: "sign-certify-not-first"
version: "0.8.0"
url: "https://docs.laminapdf.com/reference/codes/sign-certify-not-first/"
---

# sign-certify-not-first

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `Sign` op asked to certify the document with `certify`, but the file already holds a signature or a certification, so nothing was changed.

## Why

A certification signature says what may change in the file afterwards (ISO 32000-2 §12.8.2.2), and only the first signature can say it. A viewer reads the certification from the catalog's `/Perms /DocMDP`. A signature made before it would have covered a file the certification never described. A document timestamp, a usage-rights signature and an approval signature count as signatures here.

## How to fix

Sign without `certify`, so the new signature approves the file, or certify a copy that has no signature yet. To certify a file that is signed already, start again from the unsigned original.

## Example

```rust
// approval.pdf holds one signature, so a certifying Sign fails.
let params = SignParams::new(when).with_certify(DocMdpLevel::FormFill);
```

## Data fields

None.
