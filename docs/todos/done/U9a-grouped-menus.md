# U9a — The More and Page marks menus, regrouped

| Field | Value |
| --- | --- |
| ID | `U9a` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9a-grouped-menus` |
| PR title | `feat(ui): a shorter More menu with submenus, and Page marks icons` |
| Size | M (200–400) |
| PR | [#1093](https://github.com/laudebugs/laminapdf/pull/1093) |

## Goal

The More menu is a list of 21 items that runs past a short window, and the Page marks menu breaks each label word by word. The owner chose new layouts for both in December 2026 ([plan §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review)). This todo builds them, adds a setting that shows a line of description under menu items, and holds Install Lamina PDF… back until launch.

## Context

- [More menu canvas](https://claude.ai/artifact/QHWgwgt5XkEJ1qbbE5XSei), direction C: the chosen layout
- [Page marks menu canvas](https://claude.ai/artifact/2hsk64ZHQULhQ4YEBEzkXr): B by default, C with descriptions turned on
- `apps/web/src/app.tsx` and `apps/web/src/edit-menu.ts`: the More menu's items
- `packages/ui/src/content/toolbar.tsx`: the Page marks menu (`PAGE_MARKS_MENU`)
- `packages/ui/src/overlays/popover.tsx`: `Menu`, `MenuEntry` and `menuItem`; React Aria's `SubmenuTrigger`, `MenuSection` and `Separator` give submenus and groups
- `apps/web/src/offline/install.tsx`: Install Lamina PDF… is the browser's install offer

## Scope

**In scope**

- `MenuEntry` gains separators and submenus; `Menu` renders them with React Aria, so keyboard and screen readers work as in any menu
- The More menu's top level: View settings, Reader mode, Initial view…; Show history, Link; Pages ▸ (Rotate page right, Rotate page left), Protect ▸ (Sanitise document…, Redact…, Protect document…, Inspect objects); Download a copy, Export…, Print…, More file actions ▸ (Document properties…, Open another file…, Install Lamina PDF…); Close document. Undo and Redo leave the menu (the top bar has them; the palette and shortcuts keep them). The phone's More sheet follows the same groups
- The Page marks menu: an icon per mark (two new icons, header and footer and Bates numbers, in `packages/icons`), and a separator before Manage page marks…
- A setting, Settings › Appearance › Show descriptions in menus, off by default: when on, each menu item with a description shows it under its label (the Page marks items get one each)
- Install Lamina PDF… stays in More file actions ▸ but is hidden until a launch switch says the Beta and Stable channels have launched: one constant in the web app, documented where the release checklist will flip it

**Out of scope** (and which todo covers it)

- Other menus' descriptions: each can add them later now that the setting exists
- The browser's own install icon in the address bar, which Lamina can't hide

## Tasks

- [x] Separators and submenus in `MenuEntry` and `Menu`, with a browser test for opening a submenu with the mouse and with the arrow keys
- [x] The More menu's new structure in the web app and the phone sheet
- [x] The two icons, drawn on the icon set's 24 grid, with the icon gallery updated
- [x] The Page marks menu through `menuItem`, with icons and a separator
- [x] The Show descriptions in menus setting, stored with the other appearance settings, and descriptions for the Page marks items
- [x] The launch switch for Install Lamina PDF…, off; the release checklist names it
- [x] Design language §7.26 (menus) updated: separators, submenus and descriptions

## Acceptance criteria

- [x] The More menu fits a 1,280 × 720 window without scrolling
- [x] Every command the More menu had is still reachable from it or the top bar, and from the palette
- [x] Page marks labels stay on one line each
- [x] With the setting on, Page marks items show their descriptions; with it off, none do
- [x] Install Lamina PDF… doesn't show while the launch switch is off, and shows in More file actions ▸ when it is on and the browser offers an install

## Post-merge checks

None.

## Tests

Browser tests in `packages/ui/test/browser/overlays.browser.test.tsx` for separators and submenus; an e2e test that reaches Rotate page left through Pages ▸; a unit test for the launch switch.

## Docs to update

Design language §7.26; the plan's U9 to-do; the release checklist (the launch switch).

## Risks and open questions

- Submenus are slower for Redact and Protect; the palette and the top bar's Protect and Redact tools in Edit mode remain the quick routes
- Where the release checklist lives once Beta launches: the switch's comment should point at it
- Built with four departures from the canvases, for the owner to confirm ([#1093](https://github.com/laudebugs/laminapdf/pull/1093)). The canvas left out five of the menu's items: Rotate clockwise joins the view group, and Settings and a Help ▸ submenu (Keyboard shortcuts, What Lamina PDF can do, Privacy) end the menu. A phone's sheet keeps Redo, which its top bar lacks. Protect ▸ uses the shield with a check, as the set has no plain shield. Manage page marks…'s description carries no count of the file's marks.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
