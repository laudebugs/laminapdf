---
"@laminapdf/viewer": patch
---

The viewer's edit session (`viewer.edits`) now tells its listeners twice an edit, undo or redo: when the call starts, and once with its answer, where before it told them three or four times. It no longer tells them of a change that changed nothing.
