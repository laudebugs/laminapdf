# U8d — The Edit row as a task strip

| Field | Value |
| --- | --- |
| ID | `U8d` |
| Status | `done` |
| Plan | [UI/UX §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar) |
| Round / milestone | Round U (UI/UX) — U8 A tighter top bar |
| Depends on | [U8a](./U8a-one-row-top-bar.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u8d-edit-row-task-strip` |
| PR title | `feat(content): the Edit row says what has changed` |
| Size | M (200–400) |
| PR | [#1065](https://github.com/laudebugs/laminapdf/pull/1065) |

## Goal

Edit's row lists tools and a hint. The owner chose a task strip for it in December 2026 ([plan §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar)): the row starts with what has changed so far, such as "2 edits on page 9", and a Review edits button, then the tools, with Redact and Protect set apart at the end.

## Context

- `packages/ui/src/content/toolbar.tsx`: the row today
- `packages/ui/src/edit/history-panel.tsx`: the edit history, which Review edits opens

## Scope

**In scope**

- The edits summary: how many edits the session holds and on which page the last one was
- Review edits, which opens the history panel at the latest step (`edit.history`)
- The tools as today, with Redact and Protect after a divider at the end
- The hint moves out of the row, into the page area

**Out of scope** (and which todo covers it)

- The other modes' rows ([U8b](../done/U8b-fill-and-sign-row.md), [U8c](../done/U8c-comment-row.md))

## Tasks

- [x] A selector for the edits summary from the edit history
- [x] `ContentToolbar`: the summary, Review edits, and the reordered tools
- [x] The hint's new place

## Acceptance criteria

- [x] With no edits, the summary says so, and Review edits is disabled
- [x] After an edit, the summary names the count and the page, and Review edits opens the history at that step

## Post-merge checks

None.

## Tests

- Unit tests for the summary's text
- The edit-mode e2e test checks the summary after an edit

## Docs to update

- The design language's section for this row
- The UI/UX plan's U8 to-do

## Risks and open questions

- An edit that touches several pages: the summary names the last page touched

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
