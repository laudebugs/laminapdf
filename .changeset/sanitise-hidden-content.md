---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

A sanitise now removes hidden content too. The new `hidden-content` category, and its own edit `stripHiddenContent` (`StripHiddenContent` in Rust), takes out what layers turned off by default hold (text, images, comments, and then the layers themselves), content wholly outside the page, and text drawn white on nothing, under 1 point, or under something painted over it. Pages aren't turned into pictures: text stays text, and the words around a removed word stay where they were. `doc.sanitise()` includes the category when the document was opened with the extract or text module loaded; in the base module it leaves the category out, lists it as kept, and asking for it fails with `extract-module-not-loaded`.

Some hidden content stays on purpose, and the report's new `hiddenKept` list says what and why: invisible text (a scan's OCR layer, which search and copy need), text hidden by its clip, redaction marks never applied, hidden text inside a form (which more than one page may draw), text under an annotation, text drawn with a blend mode, and anything whose layer can't be decided. The report's new `hiddenContent` list names every item removed. The `hidden-content-kept` warning now appears only in builds that can't edit content.

Whether a layer is on now follows its visibility expression (`/VE`) when it has one, and treats a layer outside the configuration's intent as undecided, in `Document::optional_content_off` and the new `Document::optional_content`.
