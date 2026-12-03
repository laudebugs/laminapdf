---
"@laminapdf/sdk": patch
"@laminapdf/wasm": patch
---

A sanitise now catches more of what a file hides:

- **Hidden layers** go from tiling patterns and Type 3 fonts too, not only from pages and forms.
- **Replacement text** (`/ActualText`, `/Alt`, `/E`) that stood only for removed content goes from a form's structure elements and from property lists the page's resources name. Where the file still holds it, the report lists it as `alternate-text-kept`.
- **Text that clips** inside a form stays, with a `not-removable` entry, instead of being removed along with the clip it set.
- **References to other files:** `stripActiveContent` also removes an output intent's `DestOutputProfileRef` and an image's or form's OPI dictionary. A link to an embedded file whose name looks plain only because it uses full-width dots or percent signs, or that names a Windows device such as `NUL`, now counts as leaving the file.
- **Metadata streams** passed off as another kind of stream with a single key now make the metadata strip fail with `sanitise-incomplete` rather than keep them.

`laminapdf reveal --json` lists the objects that hold active content outside actions in `activeContent.holders`.
