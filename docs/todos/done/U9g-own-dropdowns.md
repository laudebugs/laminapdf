# U9g — Lamina's own dropdowns in place of the browser's

| Field | Value |
| --- | --- |
| ID | `U9g` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9g-own-dropdowns` |
| PR title | `feat(ui): Lamina's own dropdowns in place of the browser's` |
| Size | XL (about 1,280 changed lines, over half of them tests moved onto the shared helpers; U9h takes the form fields) |
| PR | [#1098](https://github.com/laudebugs/laminapdf/pull/1098) |

## Goal

Every select in the reader opens the browser's own picker, which the operating system draws. It ignores the theme and palette and has no room for a second line, so the edit-text inspector's Font select reads “Noto Sans — Downloads 100.3 KB the first time”. On 2026-12-10 the owner asked for Lamina's own dropdowns instead. This todo makes `Select` open a list drawn like Lamina's menus, with a check on the chosen option, group headers, disabled options and an optional second line under an option.

## Context

- `packages/ui/src/components/field.tsx`: `Select`, a native `<select>` today, used about 50 times across packages and apps
- `packages/ui/src/styles/field.css` and `popover.css`: the field's look and the menus' (`.paper-popover`, `.paper-menu-item`, an item's description line)
- `packages/ui/src/content/inspector.tsx` and `paragraph-inspector.tsx`: the font options and their "Downloads … the first time" note
- `packages/ui/src/organise/labels-dialog.tsx` and `apps/gallery/src/main.tsx`: the two raw `<select>` elements
- `apps/web/e2e/`: Playwright's `selectOption()` works only on a native `<select>`

## Scope

**In scope**

- `Select` built on React Aria's `Select`, `Popover` and `ListBox`; the field keeps its look and chevron
- The list has the menus' look, a check on the chosen option, a header per group, disabled options and an optional description line per option
- It works in light and dark, in every palette, on touch, and in a short window, where the list scrolls
- The props `Select` has today keep working at every call site; options gain an optional `description`
- The font options put “Downloads … the first time” on the description line
- The page labels dialog's Style cells and the gallery's controls use the same dropdown
- Browser tests, and every e2e test that chose an option with `selectOption()`, through shared helpers for the browser tests, the web e2e tests and the desktop e2e specs
- Design language §7.19 (the Select row), and the doc comment

**Out of scope** (and which todo covers it)

- The dropdowns and list boxes of PDF form fields in Fill & Sign: [U9h](../ready/U9h-form-field-lists.md)

## Tasks

- [x] `Select` on React Aria, with the menus' look, checks, group headers, disabled options and descriptions
- [x] The font options' description line
- [x] The labels dialog and the gallery on the new dropdown
- [x] Browser tests; e2e tests through the shared helpers
- [x] Design language §7.19; forms.md's "Native lists" records the decision

## Acceptance criteria

- [x] The Font select in the edit-text inspector opens a list in the app's theme and palette, with “Downloads … the first time” on a line under the font's name
- [x] A click, Enter, Space, Alt ↓ and the arrow keys open the list; the arrows move, letters jump to an option, Enter chooses and Escape closes with the value unchanged
- [x] A screen reader hears the field's label, the chosen value, each option with its description, and the groups
- [x] In a window too short for the list, the list scrolls inside the window
- [x] axe finds nothing in the open list

## Post-merge checks

None.

## Tests

Browser tests of `Select` in Chromium, Firefox and WebKit: opening by mouse and keys, type-ahead, groups, disabled options, the description line and axe. The e2e tests that chose options with `selectOption()` choose them through the list.

## Docs to update

Design language §7.19 (the Select row); forms.md's "Native lists"; the plan's U9 to-do.

## Risks and open questions

- Resolved: the 20 or so e2e tests that chose an option with `selectOption()` now use the shared helpers

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
