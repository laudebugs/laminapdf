# `sign-document-changed`

- Type: error
- Kind: `state` (the call isn't valid in the object's current state)

## What happened

A signature was finished on a document that isn't the one it was prepared for, or that changed after it was prepared. Nothing was written, and the document is as it was.

## Why

The signature covers the file as it stood when `prepare_signature` hashed it. Finishing makes the signed file the document's new base, which would drop an edit made since, undo a save, or put another document's bytes under this one. lamina compares the document with the prepared revision and refuses a difference.

## How to fix

Prepare the signature again after the last edit, and finish it before editing more. To sign a document that is being edited, apply the edits first.

## Example

An edit applied between `prepareSignature` and `finishSignature`, or a prepared signature finished on a second document.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/done/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [ADR 0007 §4](../decisions/0007-save-planner.md#4-canonical-order): signing is two-phase
