# `tab-order-needs-structure`

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `SetTabOrder` op asked for a tab order that needs the document's structure, and the file can't give it, so nothing was changed. Either the order was `structure` and the file isn't tagged, or the file claims PDF/UA-1 and the order wasn't `structure`.

## Why

Structure order follows the structure tree, so an untagged file has none to follow. PDF/UA-1 asks for `/Tabs /S` on every page that has annotations (ISO 14289-1 §7.18.3), so a row, column or custom order would make the file fail PDF/UA-1 validation. A custom order in such a file waits for editing the structure tree itself.

## How to fix

Use the `rows` or `columns` order, or tag the document first. For a file that claims PDF/UA-1, keep the `structure` order, or remove the claim with `RemoveConformanceClaims` if the file no longer meets it.

## Example

A `SetTabOrder` with a `custom` order on a tagged form whose XMP metadata has `pdfuaid:part` 1 fails with `tab-order-needs-structure`.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E9g](../todos/ongoing/E9g-behaviour-and-order-ops.md): write field behaviours, calculation and tab order
- [E9 plan §2.3](../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order): tab order
