# `sanitise-limit`

- Type: error
- Kind: `limit` (a `Limits` value or another resource bound was hit)

## What happened

A sanitising edit (`sanitise`, or one of `stripMetadata`, `stripAnnotations`, `stripAttachments` and `stripActiveContent`) stopped before it finished: the file needed more work than one sanitise may do, or held an object nested deeper than the sanitiser reads. The edit was undone, so nothing was removed and nothing is saved.

## Why

Every walk of a sanitise counts its steps (each object, dictionary, array and action it reads) against one budget, so a crafted file can't keep it busy without end. Ordinary files use a small part of it. Stopping halfway would leave a file that claims to be sanitised but isn't, so the edit refuses instead.

## How to fix

Sanitise the categories one at a time, which needs less work each. A file this large or deep is unusual: rewrite it with another tool first, or check what it holds with `laminapdf reveal`.

## Example

Sanitising a file whose objects are nested hundreds of levels deep.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their work budget
