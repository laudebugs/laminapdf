# U9e — Choices and follow-up steps in the command palette

| Field | Value |
| --- | --- |
| ID | `U9e` |
| Status | `ready` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9e-palette-choices` |
| PR title | `feat(ui): the palette lists a command's choices, chosen with the arrow keys` |
| Size | M (200–400) |
| PR | — |

## Goal

Choosing Theme in the command palette shows "One of: Light, Dark, High contrast, Match the system" as a placeholder, and the choice must be typed. The owner wants the palette to work like Raycast's: a command that takes one of a set lists the set, the arrow keys move through it, the current value is marked, and Enter applies it. This todo does that for every command with choices, and lists the other commands where a follow-up step in the palette would save the person a dialog.

## Context

- `packages/ui/src/commands/registry-palette.tsx`: the palette
- `packages/ui/src/commands/types.ts` (`args`, `choices`, the current value) and `args.ts` (parsing typed arguments)
- `packages/ui/src/comment/commands.ts`: a command that declares `choices` today
- `packages/ui/src/reader/appearance.tsx`: Theme and Accent, the case the owner reported

## Scope

**In scope**

- A command with `choices` opens a second step in the palette: its name as a breadcrumb, a filterable list of its choices, the current one ticked, arrow keys and Enter to pick, Backspace on an empty field to go back, Esc to close
- Theme and Accent (and the palettes, once [U9b](../ongoing/U9b-palettes.md) lands) declare their choices, so they work this way; a choice that changes the look previews as the highlight moves and reverts on Esc
- Typed arguments keep working: typing a value after the command name still runs it
- An audit of the other commands that open a dialog for one simple value (zoom presets, page appearance, go to page, rotate, export format and so on), each listed in the PR with the step it gets; those that fit this pattern get it in this PR, the rest become follow-up todos

**Out of scope** (and which todo covers it)

- Multi-field flows (Protect, Redact) stay dialogs

## Tasks

- [ ] The palette's second step: list, breadcrumb, keys, current value, filtering
- [ ] Live preview for appearance choices, reverted on Esc
- [ ] `choices` on Theme and Accent
- [ ] The audit, with the commands that fit converted
- [ ] Design language: the palette's second step

## Acceptance criteria

- [ ] In the palette, Theme, then ↓ ↓ Enter sets the third theme, with no typing
- [ ] Esc during a preview puts the previous theme back
- [ ] The second step is announced as a listbox with the command's name, and the current choice is announced as selected
- [ ] Typing "theme dark" and Enter still sets Dark

## Post-merge checks

None.

## Tests

Browser tests for the second step's keys, preview and revert; an axe check of the step; the existing palette tests unchanged.

## Docs to update

Design language (the command palette); the plan's U9 to-do; the keyboard help if it lists palette keys.

## Risks and open questions

- Previewing a theme repaints the whole app on each arrow press; throttle to one repaint a frame

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
