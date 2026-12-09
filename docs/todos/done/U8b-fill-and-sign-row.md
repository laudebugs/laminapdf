# U8b — The Fill & Sign row: a field stepper and fewer buttons

| Field | Value |
| --- | --- |
| ID | `U8b` |
| Status | `done` |
| Plan | [UI/UX §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar) |
| Round / milestone | Round U (UI/UX) — U8 A tighter top bar |
| Depends on | [U8a](./U8a-one-row-top-bar.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u8b-fill-and-sign-row` |
| PR title | `feat(forms): a field stepper in the Fill & Sign row` |
| Size | M (200–400) |
| PR | [#1063](https://github.com/laudebugs/laminapdf/pull/1063) |

## Goal

Fill & Sign's row gives its widest buttons to Previous and Next, which only do what Tab and Shift+Tab do, and they stay enabled on a file with no fields, where they do nothing. This PR puts them in one stepper that says where the person is ("Field 3 of 12"), and groups the rest of the row as the owner chose in December 2026 ([plan §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar)).

## Context

- `packages/ui/src/forms/toolbar.tsx` and `commands.ts`: the row and its commands
- `apps/web/src/forms/controller.ts`: `step()`, which moves through the fields' tab order

## Scope

**In scope**

- Previous and Next as one stepper: up and down buttons around "Field n of N" ("N fields" while none is focused)
- With no fields, the stepper reads "No form fields" and its buttons are disabled
- Highlight fields as a toggle with a shorter label
- Add a signature image as a Sign menu button
- Form data as a menu button at the end of the row

**Out of scope** (and which todo covers it)

- The other modes' rows ([U8c](../ready/U8c-comment-row.md), [U8d](../ready/U8d-edit-row-task-strip.md))
- The palette's Previous field and Next field on a file without fields: they need a way for a mode to refuse its own commands ([#1062](https://github.com/laudebugs/laminapdf/issues/1062))

## Tasks

- [x] The form controller gives the toolbar the focused stop's place in the tab order (by widget) and the number of stops
- [x] `toolbar.tsx`: the stepper, the Sign and Form data menu buttons
- [x] On a file without fields, the stepper's buttons are disabled and it says why

## Acceptance criteria

- [x] On a file with fields, the stepper names the focused field's place and moves as Tab does
- [x] On a file without fields, the stepper says so and its buttons are disabled

## Post-merge checks

None.

## Tests

- Browser tests for the stepper's text and buttons and the Sign menu
- The signatures e2e test, which opens Add a signature image from the Sign menu

## Docs to update

- The design language's section for this row
- The UI/UX plan's U8 to-do

## Risks and open questions

- A file whose fields have no tab order: the stepper follows the order `step()` already uses

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
