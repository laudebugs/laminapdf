# U9b — Palettes in light and dark

| Field | Value |
| --- | --- |
| ID | `U9b` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9b-palettes` |
| PR title | `feat(tokens): Clay, Plum, Amethyst and Forest palettes, in light and dark` |
| Size | L (400–800: tokens and generated CSS don't count) |
| PR | [#1092](https://github.com/laudebugs/laminapdf/pull/1092) |

## Goal

Lamina has one look (Paper) in light and dark, a high-contrast theme, and four accents. The owner chose more palettes in December 2026 ([plan §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review)): Clay, Plum, Amethyst and Forest, taken from buildanagent's book themes, beside Paper and High contrast. The appearance settings split into a mode (Light, Dark, Match this device) and a palette, as in buildanagent's theme picker.

## Context

- [Themes canvas](https://claude.ai/artifact/9gBMC1Vr5XADXMtqJuTmtN), direction A: the chosen picker and palettes
- buildanagent's `docs/design/book-tokens.json` and `apps/manual/src/styles/themes.css`: the source colours (Clay is its "Clay and Cream")
- `packages/tokens/tokens.json`, `scripts/generate.ts` and `CONTRAST.md`: Lamina's theme tokens and the contrast checks every theme must pass
- `packages/ui/src/reader/appearance.tsx`: `UI_THEMES`, `ACCENTS` and the `data-theme` and `data-accent` attributes

## Scope

**In scope**

- A palette dimension in the tokens: `paper` (today's light and dark), `clay`, `plum`, `amethyst`, `forest`, each with a full light and dark set of Lamina's theme tokens (surface, raised, field, text, text-2, text-3, hairline, control-border, danger, positive, warning, the tints, shadows and so on), and `high-contrast` in light and dark
- buildanagent gives each palette a background, text, soft text, rule, accent and two tints; derive Lamina's other tokens from them, and adjust any value that fails Lamina's contrast checks, recording each change in the PR
- The appearance settings: Mode (Light, Dark, Match this device) and Palette (cards showing each palette light and dark). Paper keeps its four accents; the other palettes bring their own
- Settings stored as today; an existing `high-contrast` setting becomes the High contrast palette
- The desktop app's window chrome and the sites follow the palette where they follow the theme today

**Out of scope** (and which todo covers it)

- Custom palettes or theme files (the canvas's directions B and C; not chosen)

## Tasks

- [ ] Add the palettes to `tokens.json` and the generator; emit `[data-palette][data-theme]` sets
- [ ] Extend the contrast checks to every palette in light and dark
- [ ] Split the appearance settings into mode and palette; migrate the stored setting
- [ ] The palette cards in Settings › Appearance
- [ ] Gallery entries for each palette

## Acceptance criteria

- [ ] `cargo xtask check ts` and the token tests pass, with every palette's text, controls and focus ring meeting the contrast table in `CONTRAST.md`
- [ ] Switching palette and mode changes the whole app at once, with no reload
- [ ] A stored `high-contrast` theme opens as the High contrast palette

## Post-merge checks

None.

## Tests

Token unit tests for each palette; a browser test that switches palette and checks computed colours; the existing contrast tests over the new palettes.

## Docs to update

Design language §2 (colour) and §2.8 (accents); `packages/tokens/README.md`; the plan's U9 to-do.

## Risks and open questions

- buildanagent's colours were chosen for reading a book; editor controls (borders, disabled states) may need darker values to pass. Adjust, and say which in the PR
- The startup size budget: the extra CSS is small, but measure it

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
