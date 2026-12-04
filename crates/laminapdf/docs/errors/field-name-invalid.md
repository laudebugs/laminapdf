---
title: "field-name-invalid"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/field-name-invalid/"
---

# field-name-invalid

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `CreateField` op gave a new field, or a `RenameField` op a field, a name that can't name a field, so nothing was changed.

## Why

A fully qualified name is a chain of partial names joined by periods (ISO 32000-2 §12.7.4.2), so no partial name may hold a period or be empty. A name can't be empty, hold a control character, or sit below a field that has widgets: that field is a leaf, and a leaf has no children. The data of the error says which rule the name broke.

## How to fix

Name the field with parts that hold text, joined by single periods. To put a field in a group, use a group name that no field with widgets holds.

## Example

```rust
let op = CreateField::new("address..city".into(), FieldSpec::text(), vec![widget]);
doc.apply(vec![Op::from(op)])?; // field-name-invalid: a part between periods is empty
```

## Data fields

None.
