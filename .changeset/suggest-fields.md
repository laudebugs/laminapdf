---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Find the fields a flat form asks for. `doc.suggestFields(page)` reads one page's boxes, ruled lines, runs of underscores and small squares, with the text beside each, and lists the fields they suggest: a `kind` (`"text"`, `"date"`, `"checkBox"`, `"radio"` or `"signature"`), a `bbox` in top-left page points, the `label` beside it and the `reason`. The buttons of one radio group share a `group` and a `question`. Areas an existing field covers get no suggestion. Nothing in the document changes: accept a suggestion by making a `createField` edit at its box. Rules only: on third-party forms about 84% of the fields are found and 84% of the suggestions are right (about 75% on IRS forms), round radio buttons aren't seen, and a scanned page has no vector rules to read. Needs the extract or text module.
