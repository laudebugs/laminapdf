---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

Removing hidden content now takes two more things:

- **Annotations wholly outside the page** (its `CropBox`) go, as annotations on switched-off layers do. A popup follows its parent. Form fields' widgets and unapplied redactions stay, and the report lists them. Two kinds also stay and are listed, because a viewer may draw them onto the page: a note beside it, and markup without an appearance whose points reach it.
- **Hidden text inside a form** that pages share (low contrast, tiny or covered) goes when every place that draws the form hides it. If one place shows it, or may, the text stays and the report lists it as `hidden-text-in-form`.

`laminapdf reveal --json` counts the annotations off each page in `hiddenContent.offPageAnnotations`; a popup with a parent isn't counted apart from it.
