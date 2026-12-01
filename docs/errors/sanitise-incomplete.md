# `sanitise-incomplete`

- Type: error
- Kind: `internal` (a bug in Lamina PDF)

## What happened

A sanitising edit (`sanitise`, or one of `stripMetadata`, `stripAnnotations`, `stripAttachments` and `stripActiveContent`) removed what it found, then checked the document again and found something it should have removed. The edit was undone: nothing was removed, and nothing is saved.

## Why

The check is the same scan `laminapdf reveal` runs. Finding something after the removals means the sanitiser missed a place that data can hide in this file, so it refuses rather than report a removal that didn't happen. The `data` count says how many items were left.

## How to fix

Report the file, or a copy with its content replaced, so the sanitiser can learn the place it missed. Meanwhile, run the categories one at a time to see which one fails; the others still work on the file.

## Example

Applying `{ "op": "sanitise", "args": { "categories": ["active-content"] } }` to a file whose scripts sit somewhere the sanitiser doesn't yet reach.

## Data fields

The number of items left, in the error's message.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3 and §10 item 7
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and the post-removal scan
