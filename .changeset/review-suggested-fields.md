---
"@laminapdf/viewer": minor
"@laminapdf/ui": minor
---

The viewer client's `suggestFields(index)` finds the fields a flat form's page seems to have, and `FormDesignLayer.setSuggestions` draws them as outlines a person can pick. `@laminapdf/ui` adds the review of those suggestions to form design: `SuggestionsPanel` lists them with Accept and Reject, `SuggestionInspector` changes one before it is accepted, and `SuggestionsLeaveDialog` asks before suggestions are left unreviewed. An editor mode can now take `canLeave`, which holds a switch to another mode until the person answers.
