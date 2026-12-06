---
"@laminapdf/sdk": minor
"@laminapdf/viewer": minor
---

`doc.calculationOrder()` lists a form's calculated fields in the order their calculations run: those the form's calculation order names first, then any it leaves out. The list is what `setCalculationOrder` takes, so moving a field and writing the list back changes the order without dropping a field. The Rust `Document::calculation_order` gives the same list. In the viewer, the worker client has `calculationOrder()`, and the form design layer has a tab order mode: `setTabOrder(badges)` numbers each field's tab stop on the page, and a click on a field then calls the new `onPick` option, so a reader can set the order by clicking fields in turn.
