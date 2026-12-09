# U8c — The Comment row: grouped markup tools and a comment stepper

| Field | Value |
| --- | --- |
| ID | `U8c` |
| Status | `done` |
| Plan | [UI/UX §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar) |
| Round / milestone | Round U (UI/UX) — U8 A tighter top bar |
| Depends on | [U8a](./U8a-one-row-top-bar.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u8c-comment-row` |
| PR title | `feat(comment): grouped markup tools and a comment stepper` |
| Size | M (200–400) |
| PR | [#1064](https://github.com/laudebugs/laminapdf/pull/1064) |

## Goal

Comment's row shows eleven tools side by side. This PR groups them as the owner chose in December 2026 ([plan §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar)), and adds a way to step through the file's comments from the row.

## Context

- `packages/ui/src/comment/toolbar.tsx`: the row today
- `packages/ui/src/reader/threads-panel.tsx`: the comments list

## Scope

**In scope**

- Highlight, Underline, Strike and Caret in one menu button that shows and uses the last one chosen
- Ink and Shapes in one Draw menu button
- Attach file under a More menu button
- A stepper at the end of the row, "Comment 1 of 4", that selects each comment in turn, and the comments list button after it

**Out of scope** (and which todo covers it)

- The other modes' rows ([U8b](U8b-fill-and-sign-row.md), [U8d](../ready/U8d-edit-row-task-strip.md))

## Tasks

- [x] The markup menu button, remembering its last tool for the session
- [x] The Draw and More menu buttons
- [x] Commands to select the previous and next comment, and the stepper that runs them

## Acceptance criteria

- [x] Each tool is reachable from the row with the keyboard, and its shortcut still works
- [x] The stepper selects comments in page order and says which one is selected

## Post-merge checks

None.

## Tests

- Unit tests for the grouped menus and the comment stepper
- The comment e2e tests that press the row's tools, updated

## Docs to update

- The design language's section for this row
- The UI/UX plan's U8 to-do

## Risks and open questions

- Whether the markup menu button should remember its tool across sessions: this PR keeps it for the session

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
