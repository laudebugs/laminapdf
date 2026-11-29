---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Make and delete form fields. A `createField` edit makes a text field, check box, radio group, combo box, list box or push button with its widgets, `/DA`, `/DR` and appearances, under a fully qualified name that no other field holds (`field-name-taken`, `field-name-invalid`), and creates the form when the file has none. A push button takes a caption and a SubmitForm or ResetForm action; ResetForm on a PDF/A file is refused (`pdfa-field-actions`).

In a tagged file each widget joins the structure tree as a `Form` element, and a PDF/UA-1 file warns of a field with no tooltip (`field-label-missing`). A `deleteField` edit removes a field with its widgets, its calculation-order entry and the parents it leaves empty. The result's `createdFields` lists the new field IDs, and the save planner holds both edits to field locks, signed signature fields and a usage-rights signature's `/Form` rights.

In the Rust library, `CreateField` and `DeleteField` are ops, and the `author_form` example builds a sign-up form on an existing page.
