# `field-name-still-used`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A `DeleteField` op deleted a form field, or a `RenameField` op renamed one, and something in the file still names it by the old name (or, after a rename, by a group the field left). A button's reset or submit action lists only that field, or a signature field's lock lists it, or another field's calculation reads it. The lock of a signed field is never changed. The field is deleted or renamed all the same. A rename also rewrites the lists it can, and reports a list that names the group the field moved out of.

## Why

A field list that holds other names loses the deleted name. A list that held only that name stays as it was, since an empty list means every field, which would change what the button resets or the lock covers. A calculation that reads the field keeps naming it and now reads nothing.

## How to fix

Change the list or the calculation that the data names: give the button or lock another field, or remove the calculation. Scripts that name the field in other ways aren't checked.

## Example

A form with a Reset button for `email` alone, then a `DeleteField` of `email`, lists `field-name-still-used` with the button's ID.

## Data fields

- `names`: each deleted field's `name` with the `holder` that still names it, an annotation or field ID.

## For contributors

The decisions and todos behind this code:

- [E9b](../todos/done/E9b-field-creation-ops.md): create and delete form fields
- [E9 plan §2.1](../plans/editor/e9-form-authoring.md#21-field-ops): field ops
