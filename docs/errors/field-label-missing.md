# `field-label-missing`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

The file says it conforms to PDF/UA-1, and a new form field has no tooltip. Saving the file as it is writes one that no longer meets PDF/UA-1.

## Why

A screen reader says a field's `/TU` entry when it reaches the field (ISO 32000-2 §12.7.4.1; ISO 14289-1 §7.18.1). Without one, the person hears only the field's technical name, which says little about what to type.

## How to fix

Give the field a `tooltip` when you create it: a short label such as "Home address". The warning never blocks a save.

## Example

A text field created with no tooltip in a file whose XMP metadata has `pdfuaid:part` 1, then `doc.plan()`, lists `field-label-missing`.

## Data fields

- `fields`: the IDs of the fields without a label, in the order they were created.

## For contributors

The decisions and todos behind this code:

- [E9b](../todos/ongoing/E9b-field-creation-ops.md): create and delete form fields
- [E9 plan §2.4](../plans/editor/e9-form-authoring.md#24-accessible-labels-and-tagging): accessible labels and tagging
