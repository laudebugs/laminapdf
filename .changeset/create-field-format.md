---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

`createField` takes an optional `format`, the same `FormatSpec` that `setFieldBehaviour` sets, so a text field or combo box gets its format in the same op. A date field is now a single op and a single undo step. A format on another kind of field fails with `invalid-op`, and on a PDF/A file with `pdfa-field-actions`. A usage-rights signature's right to add fields doesn't cover a format's scripts, so saving such a field breaks those rights, as setting the format afterwards would.
