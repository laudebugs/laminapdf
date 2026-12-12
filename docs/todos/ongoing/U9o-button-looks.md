# U9o — Buttons that read as buttons in every palette, and toggles with icons

| Field | Value |
| --- | --- |
| ID | `U9o` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9k](../done/U9k-calm-palettes-and-choices.md) |
| ADRs | None |
| Branch | `feat/u9o-button-looks` |
| PR title | `feat(ui): tinted buttons, outlined and danger kinds, and an icon on every toggle` |
| Size | M |
| PR | [#1123](https://github.com/laudebugs/laminapdf/pull/1123) |

## Goal

On 2026-12-11 the owner pointed out that text buttons such as Organise's Insert, Move to page… and Page setup were white boxes with a grey edge in every palette, and asked for buttons that read as buttons. Of four new directions (A tinted, B ink outline, C icon and label, D grouped tracks) and today's look, they chose to combine two:

- **A for buttons:** the everyday (secondary) button takes a tint of the palette's accent, with no border and a semibold label.
- **C for toggles:** a toggle has no box, an icon before its word and a semibold label, and is tinted with an accent edge when on.

They then asked for an **outlined** kind besides the tinted one, for **Delete** to always have a red outline, and for every toggle that lacked an icon to get one in this PR.

## Context

- `packages/ui/src/styles/button.css`: the secondary button took `field` (white in every light palette) and `control-border`
- `packages/ui/src/styles/toggle.css`, `components/toggle.tsx`: toggles were transparent, `text-3`, bold only when on, and the icon was optional
- `packages/tokens/tokens.json`: a palette's colours, per accent and mode
- [Design language §7.4](../../design/paper/design-language.md) (text buttons) and §7.24 (toggles)

## Scope

**In scope**

- A `button-tint` token (the accent 12% over `ground`) for every accent, palette and mode, with text on it held to 4.5:1
- Secondary buttons on `button-tint`, semibold, with no border; the high-contrast theme and palette keep a `control-border` edge
- A new `outline` variant: no fill, a `text-3` edge, semibold
- `danger` buttons outlined in `danger`, semibold; the comment inspector's grey override removed
- Toggles semibold on and off (`text` when off, `accent` when on), so they need no hidden bold copy; an icon required on every `ToggleButton`, or a colour dot for a colour choice
- Icons drawn for Bold, Italic, Match case, Whole words, solid and dashed borders, Web (globe) and Hex, and given to every toggle that lacked one
- Show password as a standard toggle with the eye icon

**Out of scope**

- Missing icons in menus ([U9p](../ongoing/U9p-menu-icons.md))
- The text colour picker ([U9q](../ongoing/U9q-text-colour-sets.md))
- Choices that aren't toggles: the mode switcher, page-appearance chips, palette cards, export cards, page tiles

## Tasks

- [ ] `button-tint` in `tokens.json`, its contrast pair and the generated files
- [ ] Secondary, outline and danger buttons in `button.css`
- [ ] Toggles in `toggle.css` and `toggle.tsx`; the icons; each toggle's icon
- [ ] Show password; the design language's §7.4, §7.24 and icon table

## Acceptance criteria

- [ ] In every palette, light and dark, a secondary button is tinted and semibold, with no border except in the high-contrast theme and palette, and its label passes 4.5:1
- [ ] Every toggle shows an icon (or a colour dot) before its label; none changes width when turned on
- [ ] Delete buttons with a label have a red outline (icon-only buttons, such as the Organise toolbar's Delete, keep the icon button's look)

## Post-merge checks

None.

## Tests

The tokens' contrast test (text on `button-tint`); `states.browser.test.tsx` (a toggle keeps its width and is named once); the UI browser tests in Chromium, Firefox and WebKit; screenshots of the built reader in Plum, Amethyst dark, Paper and high contrast.

## Docs to update

The design language: §2 (`field`, `control-border` and the new `button-tint`), the §4 Borders exception for tinted buttons, §7.4, §7.24, the find bar (§7.30), the §8.9 checklist and the icon table.
