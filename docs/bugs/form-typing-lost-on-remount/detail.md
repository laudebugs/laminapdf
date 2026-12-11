# Typing in a dated form field was lost when another field's answer landed

In the reader, text being typed into a form field with a format (a date, a number) could vanish while the person typed. A refused entry could also lose its text. We found both while chasing `forms-behaviour.e2e.test.ts`'s WebKit flake for [X14j](../../todos/done/X14j-remaining-reader-e2e-flakes.md), which failed 14 runs in 20.

## What the user saw

- A person types into a date field just after leaving another field. Mid-word, the field shows its stored value ("11/18/2026") in place of what they typed.
- A person types a date the form refuses (13/45/2027) and leaves the field. Another field's edit lands meanwhile. The note says the entry is wrong, but the field shows the stored date ("November 18, 2026"), not what was typed.

## Reproduce it

Open [`scripts.pdf`](../../../fixtures/forms/scripts.pdf) in the reader, type a price, Tab to the due date at once and type. On a slow machine or in WebKit the typed date is replaced. The browser tests below reproduce both cases directly, by remounting the page while a field has the focus.

## Cause

An edit to any field remounts its page in [`form-layer.ts`](../../../packages/viewer/src/layers/form-layer.ts). The focused control is taken out of the page, put back and focused again by `#focusAgain`.

1. A formatted field puts its stored value in on every focus, to show it as stored while it is edited. The layer's own refocus counted as a new visit, so it wrote the stored value over the text being typed. Taking the control out blurs it in Chromium (as the focus next moves) but not in WebKit or Firefox, so the events alone can't tell a refocus from a new visit.
2. A refused entry's answer arrives after the visit ends. When an edit redrew the form before it arrived, the field's control was made anew with the stored value, and the refusal added only its note.
