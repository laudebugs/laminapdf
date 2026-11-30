---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Write a field's format, validation and calculation, and set the calculation and tab order. A `setFieldBehaviour` edit gives a text or choice field a `format` (`number`, `percent`, `date`, `time` or `special`), a `validate` range and a `calculate` (`sum`, `average`, `product`, `minimum` or `maximum` of other fields), each `null` to remove it. The edit writes the helper calls Acrobat writes, so a field formats and totals the same in Acrobat, pdf.js and Lamina PDF. A script that isn't one of those calls is replaced and listed as a `field-script-replaced` warning. A file that claims PDF/A fails `pdfa-field-actions`.

`setCalculationOrder` lists the calculated fields in the order they calculate, and `setTabOrder` sets a page's order to `rows`, `columns`, `structure` or `custom` (the widgets in the order given; a file below PDF 2.0 keeps that order in `/Annots` with no `/Tabs`). `tab-order-needs-structure` and `tab-order-invalid` say why one is refused. In the Rust library the ops are `SetFieldBehaviour`, `SetCalculationOrder` and `SetTabOrder`, and `FieldBehaviour::helper_calls` writes a behaviour as its calls.
