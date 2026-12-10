# U9j — The window's and the browser's bars follow the palette

| Field | Value |
| --- | --- |
| ID | `U9j` |
| Status | `ready` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9b](../done/U9b-palettes.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9j-app-bar-palette` |
| PR title | `feat(ui): the window's and the browser's bars follow the palette` |
| Size | M (200–400) |
| PR | — |

## Goal

[U9b](../done/U9b-palettes.md) gave Lamina six palettes, each in light and dark, and everything Lamina draws follows them. The bars Lamina doesn't draw don't. On the desktop, the title bar is the system's own, and only switches between light and dark: in Plum dark, a system-grey bar sits above a plum app. On the web, the installed app's title bar and the phone browser's toolbar stay Paper light, whatever the mode or palette. The owner asked on 2026-12-10 for the app bar to match the theme.

## Context

- **The desktop:** `apps/desktop/src-tauri/src/windows.rs` sets the window's light or dark theme (`set_theme`) and its ground colour from the palette (`show_ground`); the title bar itself is native.
- **The web:** the reader sets no `<meta name="theme-color">`; `apps/web/plugins/pwa.ts` fixes the manifest's `theme_color` to Paper's light surface and `background_color` to its light ground.
- **The design:** a canvas of directions for the macOS title bar, made for the owner on 2026-12-10: today, A (an overlay title bar, the window buttons inset on Lamina's own top bar; recommended), B (the native bar tinted to the palette's surface) and C (a taller unified bar). The owner's choice goes here before the work starts.

## Scope

**In scope**

- **Web:** a `theme-color` meta tag the reader keeps equal to the top bar's colour as the mode and palette change, and in the manifest a dark colour for the installed app's first frame, where the browser supports one.
- **macOS:** the direction the owner chooses from the canvas. For A, the window buttons, the drag region, double-click to zoom, and full screen (where the buttons hide) all behave as they do in a native window.
- **Windows 11:** the native caption's colour set to the palette's surface (`DWMWA_CAPTION_COLOR`, with its text colour to match), keeping the native window buttons. Windows 10 keeps today's light or dark bar.
- **Linux:** the GTK header bar keeps following light or dark; drawing Lamina's own window buttons would look wrong under each desktop's theme.
- Each bar changes at once when the palette or mode changes, with no restart.

**Out of scope** (and which todo covers it)

- Lamina drawing its own window buttons on Windows or Linux: a later todo if the owner wants it.

## Tasks

- [ ] The owner's choice from the canvas, recorded here and in the design language's §7.1
- [ ] The web's `theme-color` and the manifest's dark colour
- [ ] The macOS title bar
- [ ] The Windows 11 caption colour
- [ ] The design language and the desktop's docs

## Acceptance criteria

- [ ] On the web, `theme-color` equals the top bar's colour in every palette, light and dark, and follows a change at once (a test)
- [ ] On macOS, the bar matches the top bar in every palette, light and dark, and the window buttons, dragging, double-click to zoom and full screen work as in a native window
- [ ] On Windows 11, the caption matches the palette's surface in every palette, light and dark; its title stays readable
- [ ] On Linux and Windows 10, nothing changes from today

## Post-merge checks

The desktop's nightly build checked by hand on macOS and Windows 11, in a light and a dark palette.

## Tests

- A browser test of the `theme-color` meta tag through palette and mode changes
- Rust unit tests of the caption colour chosen for each palette and mode
- The desktop e2e suite on macOS, Windows and Linux, unchanged

## Docs to update

Design language §7.1 (the top bar) and §2.9 (palettes); `docs/agents/layout.md` if a file of note is added.

## Risks and open questions

- **The canvas:** the macOS direction is the owner's to choose; until then only the web and Windows parts can start.
- **Windows 10:** it has no caption colour attribute, so its bar stays light or dark; say so in the design language.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
