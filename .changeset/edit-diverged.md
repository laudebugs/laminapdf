---
"@laminapdf/sdk": minor
"@laminapdf/viewer": minor
---

A document whose edit couldn't be taken back now refuses further edits, undos and redos with a code of its own, `edit-diverged` (kind `state`), instead of `worker-failed`, so an app can tell it apart and ask for the document to be opened again. The viewer's edit history (`@laminapdf/viewer/edit-history`) adds `RewriteSteps`, which keeps the steps that only asked the next save to rewrite the file (a sanitise that found nothing to remove but earlier versions), so undoing one drops the request only when no other step, done or dropped at the depth limit, still asks for it.
