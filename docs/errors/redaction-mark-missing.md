# `redaction-mark-missing`

- Type: error
- Kind: `usage` (the call names something that isn't there)

## What happened

Applying redactions named a mark that no page lists, or an annotation that isn't a redaction mark. Nothing was removed.

## Why

Applying takes the marks by name, never "every accepted mark", so the same edit removes the same things whenever it runs. A name that no longer finds a mark (it was deleted, or the document changed under it) can't be guessed at.

## How to fix

Read the marks again and apply the ones that are there.

## Example

Applying redactions with a mark name taken from an earlier version of the document, after that mark was deleted.

## Data fields

None. The `location` is the mark's `object` and `id`.

## For contributors

The decisions and todos behind this code:

- [E12a](../plans/editor/e12-redaction.md): the plan, §2
- [E12c](../todos/done/E12c-apply-content-removal.md): applying the marks to the page content
