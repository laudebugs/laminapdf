---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
"@laminapdf/viewer": minor
---

`updateFieldDef` takes `print`, which makes every widget of a field print or not, whatever its kind. On a PDF/A file, which must print every field, the change is reported as a conformance warning, not refused. A form widget now reads back its `caption`, the text a button shows, and the Rust `WidgetInfo` has it too. In the viewer, the form design layer gives each resize handle a 44 px target on a touch screen.
