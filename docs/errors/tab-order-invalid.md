# `tab-order-invalid`

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A `SetTabOrder` op with a `custom` order listed the page's widgets wrongly, so nothing was changed. The list misses a widget of the page, names one twice, or names an annotation that isn't a widget on that page.

## Why

A custom order moves the page's widgets within its `/Annots` array and keeps every other annotation where it was. A list that left a widget out would give it no place, and a list that named one twice would give it two.

## How to fix

List every widget of the page once, each by its annotation ID, in the order Tab should visit them. Annotations that aren't widgets are left out: they keep their places.

## Example

A page with three widgets and a `custom` order that lists two of them fails with `tab-order-invalid`.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E9g](../todos/ongoing/E9g-behaviour-and-order-ops.md): write field behaviours, calculation and tab order
- [E9 plan §2.3](../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order): tab order
