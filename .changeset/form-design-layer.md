---
"@laminapdf/viewer": minor
---

Add `FormDesignLayer`, the layer that draws a form's fields for design. Each widget is a button in design style, a dashed edge, a tint and the field's name; the selected one has eight handles and a size chip. A drag moves or resizes it, a tool draws a new one, and the arrow keys move it one point (ten with Shift), or resize it with Alt. A drag snaps to a six-point grid and to other fields' edges, which `setSnap` turns off, and Alt held turns off for the drag. The layer only shows and reports: the host makes each change as one edit.
