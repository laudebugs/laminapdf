---
title: "field-name-taken"
version: "0.8.0"
url: "https://docs.laminapdf.com/reference/codes/field-name-taken/"
---

# field-name-taken

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `CreateField` op gave a new field, or a `RenameField` op a field, a name that another field has, so nothing was changed.

## Why

A field's fully qualified name identifies it in the form (ISO 32000-2 §12.7.4.2): two fields with one name share a value. Lamina PDF never makes that happen by accident. The check covers every field of the form, and a name that a non-terminal field holds counts too, since a field and its parent can't share one.

## How to fix

Pick another name. A copy of a field takes a numbered name (`name_2`, `name_3`) for this reason. To replace the field, delete it first.

## Example

```rust
let op = CreateField::new("email".into(), FieldSpec::text(), vec![widget]);
doc.apply(vec![Op::from(op)])?; // a second "email" field fails with field-name-taken
```

## Data fields

None.
