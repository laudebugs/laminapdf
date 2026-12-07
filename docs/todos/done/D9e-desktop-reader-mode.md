# D9e — Desktop: reader mode

| Field | Value |
| --- | --- |
| ID | `D9e` |
| Status | `done` |
| Plan | [Desktop app §6 D9](../../plans/desktop-app.md#d9-reader-parity-with-the-web-app) |
| Round / milestone | Round D (desktop): reader parity, after M3 |
| Depends on | [D9c](./D9c-desktop-find-in-document.md) |
| ADRs | Follows [ADR 0008](../../decisions/0008-desktop-shell.md) |
| Branch | `feat/d9e-desktop-reader-mode` |
| PR title | `feat(desktop): reader mode` |
| Size | L (400–800: the web's reader mode moves into `packages/ui` first, then the desktop uses it; split the move into its own PR if you can) |
| PR | [#1027](https://github.com/laudebugs/laminapdf/pull/1027) (the move into `@laminapdf/ui`), then [#1030](https://github.com/laudebugs/laminapdf/pull/1030) |

## Goal

Bring reader mode to the desktop: View ▸ Reader mode turns a document's text into a reflowed column with adjustable text size, line spacing and line length, for people who find the page's layout hard to read. The item and its settings are disabled today.

## Context

- [#793](https://github.com/laudebugs/laminapdf/issues/793) and its root-cause comment.
- `packages/ui/src/commands/reader-commands.ts` (`readerModeCommands`): `view.reader-mode`, `view.reader-settings`, text smaller and larger, line spacing, line length and reset, all `delegated()`.
- `useReaderMode` lived in the web app (`apps/web/src/reader-mode.tsx`, beside `reader-crop.ts` and `reader-start.ts`). It now sits in `packages/ui/src/reader/use-reader-mode.tsx` behind `ReaderModeHost`, and `apps/web/src/reader-mode.ts` is the web's host.
- Reader mode reflows the document's text, so it needs the page text the desktop engine does not serve yet (`desktop-engine-client.ts` header). [D9c](../done/D9c-desktop-find-in-document.md) adds that read; this todo reuses it and adds structure (reading order, headings) only if the web's reader mode needs more than runs and positions.
- The reader-mode settings may share D9a's persistence; the todo reuses it, not a second store.

## Scope

**In scope**

- `view.reader-mode` and the reader settings commands in the desktop, with the mode's column rendered by the shared code.
- Persistence of the reader-mode settings through the same place as the other desktop preferences.
- The menu items enabled and ticked.

**Out of scope**

- Engine-side text extraction: [D9c](../done/D9c-desktop-find-in-document.md).
- Reading aloud or any new feature the web's reader mode lacks.

## Tasks

- [x] Fresh worktree; claim in the work PR. Confirm D9c is in `done/`.
- [x] **First:** move `apps/web/src/reader-mode.tsx` (with `reader-crop.ts` and `reader-start.ts` as they need) into `packages/ui`, behind an interface for what is app-specific (storage, the viewer, the page text); the web calls it from there, with its tests unchanged. If this alone passes 400 lines, make it its own PR and let this one follow.
- [x] Register the handlers in `apps/desktop/src/app.tsx`; add the settings state. The engine answers `Query::Reflow` (the `reflow` command), `apps/desktop/src/reader-mode.ts` is the desktop's host over it and the engine's tiles, and the settings are the shared hook's, in platform storage.
- [x] Tests, browser check, docs.

## Acceptance criteria

- [x] In the real app on macOS, Windows and Linux, Tools ▸ Reader mode (where the menus put it) is enabled with a document that has text, shows the reflowed column, and leaves it again; the shortcut works. The `reader-mode` scenario checks this in the full lane's desktop e2e job on each OS; I ran it on Linux. R works with focus in the page view. In the Linux build, a click on the page left focus on the body under WebDriver, so the scenario focuses the viewer's scroller, as the skip link does. Whether a real click focuses the page view is a post-merge check.
- [x] Text size, line spacing and line length change the column and stay for the next time; Reset restores the defaults. The settings are in platform storage, as the other preferences are, and the scenario checks that a larger size stays after leaving and entering again. A restart itself was not tried: it is a post-merge check.
- [x] A scanned document (no text) does not leave a blank window. Since U4c, the column shows each page as a picture of the page, with Open page n, as in the web reader, instead of saying there is nothing to show.
- [x] A test in the style of `use-native-menus.test.ts` shows `view.reader-mode` and the settings commands are available with the desktop's actions and a document open, and Reader mode is ticked while on.
- [x] A browser check from the user's side with real PDFs (a two-column paper, a book, a scanned file): read, resize the window, change each setting, and judge whether the text order is right. Record what was seen. In the Linux e2e build at 1440 × 900: `flowing_report.pdf` read from its tags, contents first, then "Opening files" and its paragraphs in order, with "Reader mode · from tags" in the status bar. `two-columns-reversed.pdf` read approximately, with the notice, then its heading and paragraphs in the order the web reader shows them (its e2e checks that the column drawn first reads second). `images.pdf` showed its page as a picture drawn by the engine. Larger text and Reset changed the column. Resizing the window was not tried here: it is a post-merge check.
- [x] No second copy of the web's reader mode code exists in `apps/desktop`: it mounts `useReaderMode` from `@laminapdf/ui`.

## Post-merge checks

- [ ] In the built app on macOS and Windows, a click on the page then R enters reader mode; if focus stays on the body, file a bug.
- [ ] Resize the window in reader mode: the column fits the new width and keeps the reading place.
- [ ] Choose Larger text, quit and start the app again: reader mode opens at the larger size.

## Tests

- Unit: the handlers and the settings' storage; `use-native-menus.test.ts` for availability.
- The shared reader-mode tests keep passing in `@laminapdf/ui`.
- A desktop e2e scenario: enter reader mode on a fixture and read a heading.

## Docs to update

- `docs/plans/desktop-app.md`: tick the to-do under D9.
- `docs/capabilities/README.md`: no row for reader mode; no change.
- `apps/desktop/CHANGELOG.md`.

## Risks and open questions

- **Text order.** PDFium's reading order may differ from the library's; compare on the web's fixtures.
- **Size.** The move is the larger half. The todo is L; the split above keeps each PR reviewable.

## Definition of done

- [x] Work PR opened from a fresh worktree; its first commit moves this file `ready/` → `ongoing/` with `[skip ci]`; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
