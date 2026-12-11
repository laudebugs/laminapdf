# U9m — A document grows out of its Recent row, and shrinks back into it

| Field | Value |
| --- | --- |
| ID | `U9m` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9f](../done/U9f-motion-and-feel.md) |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9m-open-from-card` |
| PR title | `feat(ui): a document grows out of its Recent row and shrinks back into it` |
| Size | S |
| PR | — |

## Goal

U9f opens a document from the home screen (#1118 runs that switch for the whole window, and this todo builds on it) by fading the home screen out while it slides 16 px aside, and closing plays that back. The owner looked at four alternatives on 2026-12-11 and chose the one that says something: the document grows out of the Recent row it came from, and shrinks back into that row when it closes. The other motions were decoration, and the motion standard animates only to explain where the reader went. The Recent list has rows, not cards, so the owner chose a row that expands to fill the document area over adding thumbnails.

## Context

- [Motion standard §3](../../guidelines/motion.md#3-view-switches-whole-views-cross-fade-the-page-stays-live): view switches, and why the page canvas stays out of the capture
- `packages/ui/src/view-switch.ts` and `packages/ui/src/styles/view-switch.css`: the `open` and `close` kinds
- `apps/web/src/app.tsx` (`useDocumentView`, `ViewerHost`) and `apps/web/src/recent.tsx` (the Recent list's entries, each with the document's fingerprint)
- The desktop opens documents in their own windows, with no switch from a start screen, so this is the web reader's

## Scope

**In scope**

- Opening a document whose entry is on the Recent list (pressed there, chosen from the palette's Open recent, or picked again with the file picker): the row grows to fill the document area as the document fades in over it, and the rest of the home screen fades out where it stands
- Closing such a document: the document area shrinks back into its row as the home screen fades in
- A document with no row (a link, a file never opened before, the list still loading, or Remember recent files off): the home screen fades, with no slide
- The motion standard's §3 table and its rules

**Out of scope**

- Thumbnails on the Recent list: the owner chose rows
- Reduced motion, a hidden page and browsers without view transitions: a plain update, as for every switch

## Tasks

- [ ] `RecentList` marks the row of the entry the app names (`origin`) with `data-document-origin`
- [ ] The web reader names that entry by the fingerprint of the document opening, open or last closed, and marks the viewer with `data-document-view` while its document has a row
- [ ] `view-switch.css`: during `open` and `close`, the marked row and viewer pair as `paper-document`, above the home screen; the home screen only fades
- [ ] Browser tests for the pairing and its fallback
- [ ] `docs/guidelines/motion.md` §3

## Acceptance criteria

- [ ] Opening a listed document captures the row and the viewer under one name, and the row's group ends on the viewer's box
- [ ] Closing it ends on the row's box
- [ ] A document with no row names nothing but the home screen, which fades with no slide
- [ ] Every switch still finishes within 300 ms, and under reduced motion nothing is captured

## Post-merge checks

None.

## Tests

A browser test in `packages/ui` for the row's mark; e2e tests in `apps/web` that read the view transition's named parts on open and close, with and without a listed row.

## Docs to update

- `docs/guidelines/motion.md` §3
- `docs/plans/ui-ux.md` U9
