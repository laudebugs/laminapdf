---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Find the fields a flat form asks for. `doc.suggestFields(page)` reads one page's boxes, ruled lines, underscores and small squares, with the text beside each, and lists suggested fields: a `kind` (`"text"`, `"date"`, `"checkBox"`, `"radio"` or `"signature"`), a `bbox` in top-left points, the `label` and the `reason`. Radio buttons share a `group` and a `question`. Areas an existing field covers get none.

Nothing changes in the document: accept a suggestion with a `createField` edit. On third-party forms about 84% of fields are found and 84% of suggestions are right, 73% on a form the rules weren't tuned on. Scans and round radio buttons aren't seen. Needs the extract or text module.
