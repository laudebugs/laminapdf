# U9l — The docs mark the current page with a tinted row in bold

| Field | Value |
| --- | --- |
| ID | `U9l` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | None |
| Branch | `style/u9l-docs-current-page` |
| PR title | `style(docs): the current page is a tinted row in bold, with no bar or underline` |
| Size | S |
| PR | [#1117](https://github.com/laudebugs/laminapdf/pull/1117) |

## Goal

The owner looked at the docs sidebar on 2026-12-11 and asked to drop the accent bar on the current page's left. Of four alternatives ([canvas](https://claude.ai/artifact/FXGzpde46N7k8UFYtaUuo7)) they chose B: a tinted row in bold, with no bar and no underline, throughout the docs app.

## Context

- `apps/docs/src/styles/paper.css` marks the sidebar's current page with `accent-tint`, `text` in 600, a 2 px inset accent bar and an accent underline. The contents rail ("On this page") underlines its current heading, which Starlight colours in the accent.
- Motion plan §3, 9 said the current page shows by an underline; the owner's choice replaces that on the docs site. Its weight is the cue that isn't colour.
- Motion plan §3, 7: selection never moves layout. The sidebar's current page changes only with the page. The contents rail's current heading changes as the reader scrolls, so real bold there would re-wrap a heading and move the list.

## Scope

**In scope:**
- The sidebar's current page (desktop and the mobile menu): `accent-tint`, `text`, 600; no bar, no underline
- The contents rail's current heading: the same row and colour, its weight drawn without changing its width
- The motion plan's rule 9 and the design language's docs notes, with the owner's decision

**Out of scope:**
- The code tabs, whose selected tab keeps Starlight's tab underline: a tab is a different control
- The website (`apps/site`), which has no sidebar

## Tasks

- [ ] The sidebar and the contents rail's current item
- [ ] Docs: the motion plan's rule 9, the design language

## Acceptance criteria

- [ ] In light and dark, the sidebar's current page is a tinted row in bold, with no bar or underline
- [ ] The contents rail's current heading is a tinted row whose width doesn't change as it becomes current
- [ ] Under forced colours the current page still stands out

## Post-merge checks

None.

## Tests

The docs site's browser tests for the sidebar's current page, if they check the bar or the underline; a check that the contents rail's heading keeps its box as it becomes current.

## Docs to update

The motion plan's §3, rule 9; the design language where it describes the docs sidebar.

## Risks and open questions

- A stroke-drawn weight can look heavier or softer than the font's own 600; compared by eye in three engines

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file to `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
