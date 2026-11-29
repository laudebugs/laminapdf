---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Change, rename and move form fields. An `updateFieldDef` edit sets or removes a field's tooltip, flags, text style, options, maximum length, default value, and a push button's caption and action, and draws the widgets again for every change that shows. A `renameField` edit gives a field a new fully qualified name, moving it under other parents and keeping the entries it took from the old ones; it rewrites the names in button actions and unsigned signature locks, and warns (`field-name-still-used`) of what it can't. 
A `moveWidget` edit moves or resizes a widget, `addWidget` shows a field again (a radio option, or another page; a field written with its widget is split first, and the result's `createdFields` carries the new field ID) and `removeWidget` takes a widget off its field.

The save planner holds each edit to field locks, signed signature fields and certification, by the field's old and new names. In the Rust library the five are ops, `laminapdf_ops::{UpdateFieldDef, RenameField, MoveWidget, AddWidget, RemoveWidget}`.
