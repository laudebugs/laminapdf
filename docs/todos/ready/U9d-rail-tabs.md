# U9d — The left rail's tabs

| Field | Value |
| --- | --- |
| ID | `U9d` |
| Status | `ready` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9d-rail-tabs` |
| PR title | `feat(ui): the left rail's tabs fit the rail` |
| Size | S (< 200) |
| PR | — |

## Goal

The left rail's tabs (Pages, Outline, Attachments and History) run into each other at the rail's width, with no space between Outline and Attachments. The owner asked for a redesign in December 2026. This todo shows the owner directions in a design canvas, then builds the chosen one.

## Context

- `packages/ui/src/reader/rail-tabs.tsx` and `packages/ui/src/shell/left-rail.tsx`: the tabs today
- Design language §7 (the rail)

## Scope

**In scope**

- Two or three directions in a design canvas (for example icon tabs with labels on hover, a tab menu, or tabs that scroll), each at the rail's narrowest and widest widths
- The owner's choice, built, with keyboard behaviour unchanged

**Out of scope** (and which todo covers it)

- The tabs' contents

## Tasks

- [ ] The design canvas and the owner's choice
- [ ] The chosen tabs, with the design language updated

## Acceptance criteria

- [ ] At the rail's narrowest width every tab's label (or name, for icon tabs) is readable and the tabs don't touch
- [ ] Arrow keys move between tabs as today

## Post-merge checks

None.

## Tests

A browser test at the rail's narrowest width that checks the tabs don't overlap.

## Docs to update

Design language (the rail); the plan's U9 to-do.

## Risks and open questions

- The owner's choice decides the size; if it is more than a restyle, split the build into its own todo

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
