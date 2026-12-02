# `edit-forbidden`

- Type: error
- Kind: `security` (passwords, permissions and encryption)

## What happened

An edit in the viewer's edit session (`@laminapdf/viewer`, or the desktop app's engine) asked for a change the file's permissions don't allow for the password that opened it. Such a change adds or changes comments, changes the content, inserts, rotates, deletes or moves pages, or fills in the form. Nothing changed.

## Why

A protected PDF can limit what a person with its open password may do. The limits are requests to readers, not a lock, and the Lamina PDF library itself doesn't enforce them. An editor built on the viewer honours them, so it refuses the edit, as it disables the tools the limits forbid.

## How to fix

Give the file's permissions password, which lifts its limits for as long as the document is open, then edit again. In the reader, choose **Enter the permissions password…**; in code, call `authenticateOwner(client, password)` from `@laminapdf/viewer` and pass what it answers to `viewer.edits.permit(security.forbidden)`.

## Example

```ts
await viewer.edits.apply([{ op: "deletePages", args: { pages: ["p2.0"] } }]); // rejects with LaminaPdfError { code: "edit-forbidden", kind: "security", … } when the file forbids assembling
```

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11f](../todos/done/E11f-protect-dialog-and-inspector.md): the editors honour a protected file's limits
