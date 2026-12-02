# `edit-diverged`

- Type: error
- Kind: `state` (the call isn't valid in the object's current state)

## What happened

An edit, undo or redo in the viewer's edit session (`@laminapdf/viewer`, or the desktop app's engine) failed part way, and taking it back failed too. The document's model and the pages drawn from it may now differ, so the document takes no more edits, undos or redos: each is refused with this code.

## Why

The edit session keeps the model and the pages drawn in step: an edit that fails after it changed the model is undone, so both are as they were. When that undo fails as well, Lamina PDF can't tell what the document holds, and further edits would build on a state nobody can see.

## How to fix

Open the document again from the file. The edits made since the last save are lost; the file on disk is as it was saved.

## Example

```ts
await viewer.edits.apply(ops); // rejects with LaminaPdfError { code: "edit-diverged", kind: "state", … } once the document diverged
```

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11g](../todos/done/E11g-sanitise-dialog-and-report.md): the Sanitise dialog names this failure in words
