---
"@laminapdf/viewer": minor
---

The form layer follows a form's own rules. It filters keystrokes, sets `inputmode` for a field's format, and formats a value when the field is left. `setForm` takes `rules` (each field's helper calls and shown text); the `check` option decides an entry when its visit ends, and a refused entry keeps its text with a message (`aria-invalid`, `role="alert"` the first time) instead of being handed over. Escape puts the last valid value back; `discardProblems()` drops every refused entry. A calculated field is an `<output>` linked to its inputs. The client reads `formBehaviours()`, `formShown()`, `validateField(id, text)` and `formScripts()`.
