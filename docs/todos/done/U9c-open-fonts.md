# U9c — The edit-text inspector offers a file's open-source fonts

| Field | Value |
| --- | --- |
| ID | `U9c` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [E6i](./E6i-bundled-fonts.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md) (content stream editing) |
| Branch | `feat/u9c-open-fonts` |
| PR title | `feat(content): get a file's open-source font to edit its text` |
| Size | L (400–800) |
| PR | [#1094](https://github.com/laudebugs/laminapdf/pull/1094) |

## Goal

Most PDFs hold their fonts as subsets: only the letters the page shows. Typing a new letter in that text fails, and the inspector says the block can't be edited. When the font is open source, Lamina can get the whole font, and the edit just works. The owner chose to offer it in the edit-text inspector, one font at a time, when the person is editing that text ([open fonts canvas](https://claude.ai/artifact/TiYtovf5WB8z4bTU3yNrng), direction A).

## Context

- [Open fonts canvas](https://claude.ai/artifact/TiYtovf5WB8z4bTU3yNrng), direction A: the four states (found, getting, ready, not open source)
- [Issue #1081](https://github.com/laudebugs/laminapdf/issues/1081), decided 2026-12-10: a mirror on Lamina's own origin, built from pinned Fontsource npm packages and checked against their checksums. The reader fetches a small index of family names, and each font file only when asked for; it never calls Fontsource's API or the jsDelivr CDN, so it still makes no third-party requests. Confirm Fontsource's current packages and licence metadata before building on them
- [E6i](../done/E6i-bundled-fonts.md) and `packages/content/src/fonts/registry.ts`: the font registry, pinned sources and how bundled fonts are fetched, cached and embedded as subsets
- [E7f](../done/E7f-font-handling-and-styling.md): font handling in edits, the fallback chain and the "missing" messages
- `packages/ui/src/content/paragraph-inspector.tsx`: the inspector's font field and notes

## Scope

**In scope**

- Reading a font's family from its PDF name (dropping the `ABCDEF+` subset prefix and style suffixes) and matching it against an index of open-source families with their licences
- The inspector's offer when the block's font is a subset missing letters and has a match: Get <family>, with the licence and where it comes from; a progress state with Cancel; the ready state, where the font field says the whole font is in use
- A font that isn't open source keeps today's Add a font file… and offers a near match from the bundled fonts
- The fetched font is cached like the bundled fonts, used for the edit, and embedded as a subset on save
- Offline or failed fetches say so and leave the text as it was

**Out of scope** (and which todo covers it)

- Getting fonts when a file opens, or a Fonts list in Document properties (the canvas's directions B and C; not chosen)

## Tasks

- [x] The family-name parser, with unit tests over real PDF font names
- [x] The open-fonts mirror, built from pinned Fontsource packages with their checksums and licences, and its index of family names (#1081)
- [x] The fetch, cache and registry entry for a fetched font
- [x] The inspector's four states
- [x] The network log and privacy page name the new request

## Acceptance criteria

- [x] On a fixture whose text is set in a subset of an open font (for example Inter), typing a letter the subset lacks works after Get, and the saved file embeds it
- [x] On a fixture with a proprietary subset font, the inspector offers Add a font file… and a near match, and fetches nothing
- [x] Offline, the offer says it can't get the font and the text is unchanged
- [x] Only the family name is sent; the network log shows the request

## Post-merge checks

None.

## Tests

Unit tests for the name parser and matcher; an e2e test on each fixture above; a test that no request carries document content.

## Docs to update

The privacy page if the source is new; the plan's U9 to-do; `packages/content` README.

## Risks and open questions

- Name matching: PDFs name fonts loosely ("Inter-SemiBold", "InterVariable", "ABCDEF+Inter,Bold"); match conservatively and show the family before fetching
- Metrics: the whole font must match the subset's glyph widths, or existing text reflows; check widths before using it

## Notes

- The mirror: nine families (Carlito, EB Garamond, Inter, Montserrat, Noto Sans, Noto Serif, Open Sans, Poppins, Roboto), all OFL-1.1 with no reserved font name, pinned at Fontsource 5.3.0 in the `open-fonts` catalog; about 20 MB, written by `apps/web/plugins/open-fonts.ts` into `open-fonts/<family>-<version>/`. How far it grows, and whether its files move off the Pages upload, is [#1096](https://github.com/laudebugs/laminapdf/issues/1096).
- The fixtures: `fixtures/golden/text-latin.pdf` (a Noto Sans subset) stands for Inter, and the proprietary case is the same file with its font renamed `HelveticaNeue-Lt`, so no proprietary font enters the repository.
- Departures from the canvas: the source line names the reader's own copy built from Fontsource (#1081), not `fonts.lamina.app` and Google Fonts; the family isn't bold inside the catalogue's sentences; the not-open-source offer shows once typing needs letters the file lacks, not on every pick; the progress bar counts files, not bytes; the Ready detail doesn't claim the font stays on the device, because the lazy cache is dropped with each release.
- Only the family and the face (weight and style) reach the server, in the files' paths; the source line says so. The index is fetched the first time a subset font is picked, also for a font that isn't open source; it lists family names only.
- Metrics: the core keeps every letter the file's own subset has in that subset and draws only the new letters from the whole font, as a new subset of the same name, so existing text can't reflow. A file subsetting another version of the font may draw its new letters a little differently.
- `packages/content` has no README; the mirror is described in `packages/fonts/README.md` and `docs/agents/layout.md`.
- The desktop reader has no mirror: its index fetch fails, so it offers nothing and warns once in the console.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
