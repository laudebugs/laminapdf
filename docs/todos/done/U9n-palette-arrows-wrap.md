# U9n — The command palette's arrows wrap round

| Field | Value |
| --- | --- |
| ID | `U9n` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | None |
| Branch | `fix/palette-arrow-wrap` |
| PR title | `feat(ui): the command palette's arrows wrap round at either end` |
| Size | S |
| PR | [#1122](https://github.com/laudebugs/laminapdf/pull/1122) |

## Goal

The owner asked on 2026-12-11 that ↓ on the command palette's last row go back to the first. Today the arrows stop at either end, so reaching a command at the top from the bottom of a long list takes many presses, or Home.

## Context

- `packages/ui/src/overlays/palette.tsx`: the palette's list is React Aria's `ListBox` inside an `Autocomplete`, with the focus kept in the input; `ListBox` takes `shouldFocusWrap`
- The ARIA practices guide's combobox pattern allows either behaviour; the browser's own lists and most command palettes wrap

## Scope

**In scope**

- ↓ on the last row goes to the first, ↑ on the first to the last, in the list of commands and in a command's list of choices
- Home, End, Page Up and Page Down unchanged; disabled rows still skipped

**Out of scope**

- Menus, which follow their own keys

## Tasks

- [x] `shouldFocusWrap` on the palette's `ListBox`
- [x] The palette test's key sequence: the arrows wrap

## Acceptance criteria

- [x] In Chromium, Firefox and WebKit, ↓ from the last row makes the first active and ↑ from the first makes the last active, with focus kept in the input

## Post-merge checks

None.

## Tests

`palette.browser.test.tsx`, "answers each APG combobox key from the input, which keeps focus".

## Docs to update

None.
