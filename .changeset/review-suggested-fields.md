---
"@laminapdf/viewer": minor
"@laminapdf/ui": minor
---

The viewer client's `suggestFields(index)` suggests fields for a page of a flat form, and `FormDesignLayer.setSuggestions` draws them as outlines a person can pick. `@laminapdf/ui` adds the review of those suggestions to form design: `SuggestionsPanel` lists them with Accept and Reject, `SuggestionInspector` changes one before it is accepted, and `SuggestionsLeaveDialog` asks before suggestions are left unreviewed. An editor mode can now take `canLeave`, which can hold a switch to another mode while the mode asks the person first.
