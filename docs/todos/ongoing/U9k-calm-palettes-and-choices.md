# U9k — Calmer dark palettes, no Clay, and choices in the command palette

| Field | Value |
| --- | --- |
| ID | `U9k` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9b](../done/U9b-palettes.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9k-calm-palettes-and-choices` |
| PR title | `feat(ui): calmer dark palettes, no Clay, and a command's choices in the command palette` |
| Size | L (tokens are generated and don't count) |
| PR | [#1112](https://github.com/laudebugs/laminapdf/pull/1112) |

## Goal

The owner reviewed U9b's palettes on 2026-12-11 ([canvas](https://claude.ai/artifact/WXKFu2sJMrdSzxB3XnZs3B)): their colours are too strong and distract from the document. In dark mode, Plum, Amethyst and Forest take direction A, at about a third of the chroma in the frame, half in the text and 60% in the accent; their light modes stay as they are. Clay goes, as it is too close to Paper. In the same review the owner chose how a command with choices works in the command palette (direction 1): Enter on Mode or Palette turns the command palette into that command's choices, the arrow keys move through them and Enter applies one, so nobody has to read "One of: Light, Dark, Match this device" and type one. This todo takes in U9e, which planned that step.

## Context

- The canvas above: the Light and Dark boards (Today, A, B, C for each palette) and the three Choices boards; direction 1 is the chosen one
- `packages/tokens/tokens.json` (`palette.*`), `scripts/model.ts` (`PALETTES_BESIDE_PAPER`) and the contrast checks in `test/contrast.test.ts`
- `packages/ui/src/reader/appearance.tsx`: `UI_PALETTES`, the Mode and Palette fields and the `view.theme` and `view.palette` commands
- `apps/web/public/appearance.js` and the web reader's stored appearance; `apps/desktop/src-tauri/src/prefs.rs` (`Palette`), `windows.rs` (the window's colours) and `menus.json`
- `packages/ui/src/commands/registry-palette.tsx`, `types.ts` (`args`, `choices`) and `args.ts` (typed arguments)

## Scope

**In scope**

- Plum, Amethyst and Forest's dark colours: the ground, surface, gutter, hairline and accent tint at about a third of their chroma in OKLCH, the text at half, the accent at 60%, keeping each colour's lightness and hue so every contrast pair the token checks hold still passes
- Clay removed from the tokens, the reader, the desktop's menus and window colours and the tests; a stored `clay` (web and desktop) reads as Paper
- The command palette's second step: a command with `choices` opens a list of them, with the command's name as a chip in the field; ↑ ↓ and Enter pick, the current choice is ticked, typing filters, Backspace in the empty field goes back, Esc closes
- Mode and Palette declare their choices; Palette's rows show each palette's ground and accent as a swatch, and the highlighted choice previews behind the palette, put back on Esc
- Typed arguments keep working: "mode dark" and Enter still sets Dark

**Out of scope** (and which todo covers it)

- Commands that open a dialog for one value (zoom presets, go to page, rotate): each can take the second step later; this PR lists them in its description
- The desktop title bar following the palette: U9j (#1103)

## Tasks

- [ ] Tokens: the three dark palettes' new colours; Clay's palette removed; contrast tables regenerated
- [ ] Reader and desktop: Clay out of `UI_PALETTES`, the messages, `appearance.js`, `Palette` and `menus.json`; a stored `clay` reads as Paper
- [ ] The palette's second step, its keys, filtering and current choice
- [ ] Mode and Palette's choices; Palette's swatches and the live preview, reverted on Esc
- [ ] Design language: the palettes (§2.9) and the command palette's second step

## Acceptance criteria

- [ ] In the command palette, Mode, Enter, ↓ ↓ Enter sets Dark, the second mode, with no typing; the same for Palette
- [ ] Esc while previewing a mode or palette puts the previous look back
- [ ] The second step is announced as a listbox named after the command, and the current choice with "Current" in its description
- [ ] "mode dark" and Enter still sets Dark
- [ ] A stored Clay opens as Paper, on the web and on the desktop
- [ ] Every palette passes the token contrast checks in light and dark

## Post-merge checks

None.

## Tests

Token tests for the new colours and Clay's removal; browser tests for the second step's keys, filter, back, preview and revert, with an axe check; the appearance tests for a stored Clay; the desktop's prefs test for a stored Clay.

## Docs to update

Design language §2.9 and the command palette; the plan's U9 to-do list and its Themes line; the tokens README; `apps/web/ACCESSIBILITY.md`.

## Risks and open questions

- Previewing a mode or palette repaints the whole app on each arrow press; one repaint a frame at most
- U9j (#1103) adds the palettes' colours to the desktop's window; whichever merges second drops Clay there too

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
