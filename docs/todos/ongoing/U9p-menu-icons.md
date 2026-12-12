# U9p — An icon on every menu item

| Field | Value |
| --- | --- |
| ID | `U9p` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9o](./U9o-button-looks.md) |
| ADRs | None |
| Branch | `feat/u9p-u9q-menu-icons-and-colours` (with U9q, at the owner's request) |
| PR title | `feat(ui): an icon on every menu item` |
| Size | M |
| PR | [#1124](https://github.com/laudebugs/laminapdf/pull/1124) |

## Goal

On 2026-12-11 the owner found menus with items missing their icons (Page setup, Save) and asked what else was missing. An audit found three kinds of gap: menus that drop the icon a command already has, commands with no icon at all, and two menus whose labels fall into the icon column.

## Context

- `packages/ui/src/overlays/popover.tsx`: `Menu` and `MenuEntry`, whose `icon` is optional; an item with none leaves its 16 px column empty
- Menus that drop their commands' icons: `organise/toolbar.tsx` (Insert, More page actions, Page setup), `edit/save-ui.tsx` (Save), `comment/panel-menu.ts` (the Comments panel's More)
- Commands with no icon: `pages.edit-boxes`, `make-landscape`, `make-portrait`, `pages.reverse`, `pages.select-all`, `document.split`, `document.merge`, `file.save-as`, `file.save-optimised`, `initial-view`
- Menu items with no icon: the web More menu's Inspect objects and Open, the six Comments More commands, the page's context menu, the zoom presets, the Sanitise report's Export items
- `comment/comments-panel.tsx`: the Filter and Status menus' hand-built items have no icon column, so their labels sit in it

## Scope

**In scope**

- Menus pass their commands' icons
- An icon for every menu item, drawing new ones where the set has none (save, save as, landscape, portrait, reverse, split, merge, page boxes)
- The Filter and Status menus' items laid out like every other menu's

**Out of scope**

- Toggles and buttons ([U9o](../ongoing/U9o-button-looks.md))

## Tasks

- [ ] Pass icons through the three menu adapters
- [ ] Draw the missing icons and give each command one
- [ ] Fix the Filter and Status menus

## Acceptance criteria

- [ ] No menu in the web or desktop reader shows an item without an icon
- [ ] A test fails when a menu item has no icon

## Post-merge checks

None.

## Tests

A UI browser test over every menu's items; the icon package's lint.

## Docs to update

The design language's icon table and §7.26 (menus).
