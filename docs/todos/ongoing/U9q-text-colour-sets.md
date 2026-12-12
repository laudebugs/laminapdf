# U9q — Text colour: a colour button opening sets of colours, and a picker

| Field | Value |
| --- | --- |
| ID | `U9q` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9o](./U9o-button-looks.md) |
| ADRs | None |
| Branch | `feat/u9p-u9q-menu-icons-and-colours` (with U9p, at the owner's request) |
| PR title | `feat(ui): text colour from sets of colours or the picker` |
| Size | M |
| PR | [#1124](https://github.com/laudebugs/laminapdf/pull/1124) |

## Goal

On 2026-12-11 the owner asked for different text colours in the edit-text inspector, with a preselected group of colours by default and the colour picker for any other. Of three layouts they chose the second: the inspector shows one colour button with the current colour; pressing it opens every set (Standard, Muted, Bold) in one grid, with "Pick a colour…" at the bottom.

## Context

- `packages/ui/src/content/commands.ts`: `CONTENT_COLOURS` (ink, grey, teal, red) and custom hex colours
- `packages/ui/src/content/inspector.tsx`: `ColourRow` draws the swatches and the "Custom…" swatch
- The proposed sets, each readable on white (4.5:1 or more): Standard (ink, graphite, navy, blue, teal, green, red, purple), Muted (charcoal, slate, denim, sage, ochre, brick, plum, moss), Vivid (black, royal, cyan, emerald, orange, crimson, magenta, violet; not "Bold", which would clash with the Bold toggle beside it)

## Scope

**In scope**

- The three sets as document colours, Standard by default
- One colour button in the inspector, naming and showing the current colour, opening the sets and the picker
- Keyboard: arrow keys move through the grid, Enter chooses, Escape closes

**Out of scope**

- Comment and bookmark colours, which keep their swatches

## Tasks

- [ ] The sets in `commands.ts`, with names for each colour
- [ ] The colour button and its popover
- [ ] Wire it into the edit-text and paragraph inspectors

## Acceptance criteria

- [ ] Every preset passes 4.5:1 on white
- [ ] A colour chosen from a set or the picker applies to the selected text, as one edit

## Post-merge checks

None.

## Tests

UI browser tests for the button and popover; an e2e test that chooses a preset and a picked colour and saves.

## Docs to update

The design language's §7.12 (swatches).
