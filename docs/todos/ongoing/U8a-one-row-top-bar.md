# U8a — A one-row top bar

| Field | Value |
| --- | --- |
| ID | `U8a` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar) |
| Round / milestone | Round U (UI/UX) — U8 A tighter top bar |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u8a-one-row-top-bar` |
| PR title | `feat(ui): a one-row top bar` |
| Size | M (200–400) |
| PR | [#1061](https://github.com/laudebugs/laminapdf/pull/1061) |

## Goal

With a document open in the editor, the top bar wraps to two rows on most laptop windows, so the page starts three rows down once a mode's tools are added. This PR makes the bar one row on a window 1,200 px wide or more: fewer controls stay in it, and the rest move into menus. It is the first part of the top bar the owner chose in December 2026 ([plan §6, U8](../../plans/ui-ux.md#u8-a-tighter-top-bar)).

## Context

- [Design language §7.1 and §7.2](../../design/paper/design-language.md#71-top-bar): the bar's anatomy and the mode switcher, which this PR changes
- `packages/ui/src/reader/top-bar.tsx`, `zoom-control.tsx`, `packages/ui/src/edit/edit-area.tsx`, `packages/ui/src/styles/reader.css` and `mode-switcher.css`: the bar today

## Scope

**In scope**

- The mode switcher as a segmented control: one bordered group, the current mode on the `accent-tint` fill
- Zoom as one button showing the percentage; its menu gains Zoom in and Zoom out above Fit width, Fit page, Actual size and the presets
- Link, Reader mode (or Reader settings while it is on) and View settings move into More, which opens View settings' popover from the More button
- Save moves to the end of the row
- Tighter spacing (16 px between the bar's groups, 8 px among its tools) and, below 1,440 px, the Commands button as its shortcut chip alone: measured in a browser, the bar needed both to fit one row on a 1,290 px window with a long file name
- Spec §7.1 and §7.2 updated to match

**Out of scope** (and which todo covers it)

- The Fill & Sign row ([U8b](../ready/U8b-fill-and-sign-row.md)), the Comment row ([U8c](../ready/U8c-comment-row.md)), the Edit row ([U8d](../ready/U8d-edit-row-task-strip.md))
- The phone's bars, which keep their own layout
- The Organise row, which the owner left as it is

## Tasks

- [ ] `mode-switcher.css`: the segmented look
- [ ] `ZoomControl`: one menu button, with Zoom in and Zoom out in its menu
- [ ] `ReaderTopBar`: More gains View settings, Reader mode or Reader settings, and Link; the bar no longer shows them as buttons; Save comes last
- [ ] `EditArea`: Link and Save leave it; Save is the top bar's last control
- [ ] The web and desktop apps pass the parts where they now go
- [ ] Spec §7.1 and §7.2

## Acceptance criteria

- [ ] At 1,200 px wide, with a document open in Edit mode and unsaved changes, the top bar is one row
- [ ] Every control that moved runs the same command from its menu, with its shortcut shown
- [ ] View settings opens its popover from More; keyboard focus returns to More when it closes
- [ ] The tests that drove the old buttons drive the new menus

## Post-merge checks

None.

## Tests

- Unit tests in `packages/ui/test` for the top bar's More entries and the zoom menu
- The web e2e tests that press the Reader toggle, View or zoom buttons, updated
- A browser check of the bar at 1,200 px and 1,440 px

## Docs to update

- Design language §7.1 and §7.2
- The UI/UX plan's U8 to-do

## Risks and open questions

- Reader mode and View settings lose one-press access; their shortcuts and the palette still reach them
- The gallery's screenshots of the bar can't be refreshed on this machine: `gallery --update` times out in Docker here

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
