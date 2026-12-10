# U9h — Lamina's own lists for PDF form fields

| Field | Value |
| --- | --- |
| ID | `U9h` |
| Status | `ready` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9g](../ongoing/U9g-own-dropdowns.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9h-form-field-lists` |
| PR title | `feat(viewer): Lamina's own lists for a form's drop-downs and list boxes` |
| Size | L (400–800) |
| PR | — |

## Goal

In Fill & Sign, a PDF form's dropdowns and list boxes are still the browser's `<select>`, and a dropdown that takes typing is an `<input>` with a `<datalist>`. The owner decided on 2026-12-10 that Lamina draws its own dropdowns, and [U9g](../ongoing/U9g-own-dropdowns.md) did that for the app's `Select`. This todo gives the form fields the popup that forms.md's Fill & Sign design board draws: a `<button aria-haspopup="listbox">` that opens a listbox, drawn like `Select`'s list.

## Context

- `packages/viewer/src/layers/form-layer.ts`: the form layer, plain DOM with no React; `#choice` and `#typedChoice` build the controls
- [forms.md](../../design/paper/forms.md): the board's popup, "Choices" (each change commits) and "Native lists"
- `apps/web/e2e/forms.e2e.test.ts` and the other form e2e tests: they choose options with `selectOption()`
- `packages/test-utils/src/webkit-select.ts`: the CSP checks ignore the report WebKit raises when it draws a native `<select>`. React Aria's hidden `<select>` remains, so the reader's e2e helper may still need that exception

## Scope

**In scope**

- A dropdown field opens a listbox popup drawn like `Select`'s list, anchored to the widget; the chosen option has a check; a read-only field opens nothing
- A multi-choice list box stays an inline list (it is not a drop-down) but is drawn by Lamina, with the arrows, Space, Shift and Ctrl or ⌘ choosing as a native list does
- A dropdown that takes typing filters its options as the person types, as React Aria's `ComboBox` does
- Values and commits behave as today: each change commits one step, and the redraw after it keeps the control, or closes an open popup cleanly
- forms.md's "Native lists" note updated; the e2e tests choose through the popup

**Out of scope** (and which todo covers it)

- The phone's form sheet (P04): no todo, it stays as it is

## Tasks

- [ ] The drop-down popup in the form layer
- [ ] The drawn list box, single and multiple choice
- [ ] The dropdown that takes typing
- [ ] e2e tests through the shared helper; the WebKit `<select>` exception dropped from the reader's checks if nothing needs it

## Acceptance criteria

- [ ] A dropdown field opens a list in the app's theme, and choosing an option commits it as one undo step
- [ ] Every form field is usable with the keyboard alone, and a screen reader hears the field, its value and its options
- [ ] The form e2e tests pass in Chromium, Firefox and WebKit

## Post-merge checks

None.

## Tests

Viewer tests of each control's keys and commits; the form e2e tests in every engine; axe on an open popup.

## Docs to update

forms.md ("Native lists", the accessibility paragraph); the plan's U9 to-do.

## Risks and open questions

- The form layer redraws a field after each edit; an open popup must survive the redraw or close cleanly

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
