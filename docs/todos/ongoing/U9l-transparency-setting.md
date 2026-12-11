# U9l — A Transparency setting for the macOS window's bars

| Field | Value |
| --- | --- |
| ID | `U9l` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9j](./U9j-app-bar-follows-the-palette.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9l-transparency-setting` |
| PR title | `feat(desktop): a Transparency setting for the macOS window's bars` |
| Size | S (100–400) |
| PR | — |

## Goal

[U9j](U9j-app-bar-follows-the-palette.md) makes the macOS window's tab strip, top bar and rail translucent over the sidebar material, and solid while macOS's Reduce transparency is on. The only way to change that is the system-wide setting, which also changes the Dock, the menus and every other app. The owner asked on 2026-12-11 for a setting in Lamina with three choices: follow the device, on, and off.

## Context

- **What decides it today:** `apps/desktop/src/window-chrome.ts` reads Reduce transparency through Rust (`system_transparency`, and the `chrome://reduce-transparency` event when it changes) and sets the root's `data-translucent`, which `app.css` reads.
- **The pattern to follow:** Settings › Motion, a preference the main process keeps (`prefs.rs`) that the webview combines with the system's setting (`motion.ts`); and Settings › Graphics, a desktop-only choice whose words stay in the desktop app.

## Scope

**In scope**

- A `transparency` preference, `system` (the default), `on` or `off`, kept in `preferences.json` with the others; an unknown value reads as `system`.
- Settings › Appearance and accessibility › Transparency: "Match this device", "On" and "Off", on macOS only. With "Match this device" it says what Reduce transparency is set to.
- The bars are translucent with On, solid with Off, and follow Reduce transparency with "Match this device". Each change applies at once, in every window.
- Off macOS the window has no material behind it: Rust's `system_transparency` answers `null` there, the bars stay solid and Settings doesn't offer the choice.

**Out of scope**

- High contrast and forced colours keep the bars solid whatever the choice, as U9j has them.
- A View menu item for the choice.

## Tasks

- [ ] The preference in Rust, and `system_transparency`'s `null` off macOS
- [ ] The rule and the hook (`transparency.ts`), taken out of `window-chrome.ts`
- [ ] The Settings field
- [ ] Tests

## Acceptance criteria

- [ ] On macOS, On keeps the bars translucent with Reduce transparency on, Off keeps them solid with it off, and "Match this device" follows it changing, without a restart
- [ ] The choice is kept across restarts and shared by every window
- [ ] On Windows and Linux, Settings shows no Transparency choice and nothing changes

## Tests

- Unit tests of the rule for each choice and each state of Reduce transparency, and of following the setting
- Rust tests of the preference's names and default, and that Settings offers exactly the choices Rust reads
