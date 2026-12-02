---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

A sanitise now removes hidden content too. The new `hidden-content` category, and its own edit `stripHiddenContent` (`StripHiddenContent` in Rust), takes out what layers turned off by default hold (text, images, comments, and then the layers themselves), content wholly outside the page, and text drawn white on nothing, under 1 point, or under something painted over it. Pages aren't turned into pictures: text stays text, and the words around a removed word stay where they were. `doc.sanitise()` includes the category when the document was opened with the extract or text module loaded; in the base module it leaves the category out, lists it as kept, and asking for it fails with `extract-module-not-loaded`.

Some hidden content stays on purpose, and the report's new `hiddenKept` list says what and why: invisible text (a scan's OCR layer, which search and copy need), text hidden by its clip, redaction marks never applied, hidden text inside a form (which more than one page may draw), text under an annotation, text drawn with a blend mode, content just past the page's edge whose ink may reach onto it, and anything whose layer can't be decided. The report's new `hiddenContent` list names every item removed. The `hidden-content-kept` warning now appears only in builds that can't edit content.

Whether a layer is on now follows its visibility expression (`/VE`) when it has one, and treats a layer outside the configuration's intent as undecided, in `Document::optional_content_off` and the new `Document::optional_content`.

Text extraction and `laminapdf reveal` no longer give a colour to text drawn under a blend mode other than `Normal` or under a soft mask, where the colour on the page depends on what lies beneath: such text is no longer flagged as low contrast, and a run no longer splits where only its blend mode changes its colour.

Replacement text goes with what it stood for. When hidden content goes, a sanitise clears `/ActualText`, `/Alt` and `/E` from the marked content that held it and from every structure element above it, and reports each as `alternate-text`. This can drop accessibility text you meant to keep: a figure's `/Alt` goes when white text under its image goes, though the image stays. Replacement text it can't clear (a property list shared through the page's resources, a form's structure) is listed as `alternate-text-kept`.
