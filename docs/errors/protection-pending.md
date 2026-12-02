# `protection-pending`

- Type: error
- Kind: `state` (the call isn't valid in the object's current state)

## What happened

The desktop app was asked to save a copy with a protect or a removal of protection (Save a protected copy…) while another change of protection waits for the document's next save. Nothing was written, and the document is as it was.

## Why

A change of protection changes no object, so the copy's change can't be taken back by an undo the way other changes are. Writing the copy would replace the change that waits for the save.

## How to fix

Save the document, or undo its waiting change of protection, then save the protected copy again.

## Example

The desktop engine answers a `SaveCall::CopyWith` whose log holds `setEncryption` or `removeEncryption` with this code while the document's own change of protection waits.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11f](../todos/done/E11f-protect-dialog-and-inspector.md): Save a protected copy… on the desktop
