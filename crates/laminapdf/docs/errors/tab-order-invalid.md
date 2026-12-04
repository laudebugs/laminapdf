---
title: "tab-order-invalid"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/tab-order-invalid/"
---

# tab-order-invalid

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
