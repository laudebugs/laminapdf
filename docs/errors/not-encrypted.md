# `not-encrypted`

- Type: error
- Kind: `state` (the call isn't valid in the object's current state; it may succeed after a change)

## What happened

A `removeEncryption` operation, or a permissions password (`authenticateOwner`, `Document::authenticate_owner` in `laminapdf` and `laminapdf-ops`), was given for a file that isn't encrypted. The low-level `laminapdf_cos::Document::authenticate_owner` raises no error here: it returns without changing anything, and the layers above report this code.

## Why

The file has no protection to remove and no permissions password to check.

## How to fix

Check whether the file is encrypted first (`encryptionInfo()` returns `undefined` for a file that isn't) and offer to remove protection only when it is. To drop a `setEncryption` that hasn't been saved yet, cancel it instead.

## Example

Applying `{ "op": "removeEncryption", "args": {} }` to a file that opens without encryption.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.2
- [E11c](../todos/done/E11c-remove-security.md): removing and changing protection
