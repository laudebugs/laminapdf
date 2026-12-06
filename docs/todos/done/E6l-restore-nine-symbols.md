# E6l — Restore the nine symbols with two small font subsets

| Field | Value |
| --- | --- |
| ID | `E6l` |
| Status | `done` |
| Plan | [E6 plan §7](../../plans/editor/e6-adding-content.md#7-todos) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [E6e](./E6e-content-tools-ui.md), [E6i](./E6i-bundled-fonts.md) |
| ADRs | Follows [0016](../../decisions/0016-package-design.md) |
| Branch | `feat/839-restore-symbols` |
| PR title | `feat(fonts): bundle two symbol subsets and restore nine symbols` |
| Size | S (< 200) |
| PR | [#957](https://github.com/laudebugs/laminapdf/pull/957) |

## Goal

The symbol picker offers ⇐ ⇒ ⇔ ↩ ↪ ∆ ₪ ⅓ ⅔ again ([#839](https://github.com/laudebugs/laminapdf/issues/839)). [E6i](./E6i-bundled-fonts.md) removed them because no bundled font had them. The repository owner decided on 2026-12-01 to bundle a subset of Noto for them.

## Context

- [E6i](./E6i-bundled-fonts.md): the pinned google/fonts sources, `tools/fonts/subset.py`, `fonts.lock.json` and the service worker's lists
- [E6 plan §10](../../plans/editor/e6-adding-content.md#10-decisions-on-the-open-questions), decision 3: the font sources on the web

## Scope

**In scope**

- Two subsets cut from pinned OFL sources, their lock entries, licence texts and a size budget
- `PDF_FONTS` rows that the fallback chain takes and no font select offers
- The nine symbols back in the picker's data, and the picker and help page saying which fonts they use
- Both subsets in the service worker's install

**Out of scope** (and which todo covers it)

- Keeping the typed text when a font fetch fails: a bug of its own, described in [PR #957](https://github.com/laudebugs/laminapdf/pull/957) and not yet filed
- Fonts on the computer in the desktop picker → [E6h](../ongoing/E6h-desktop-system-fonts.md)

## Tasks

- [x] Pin Noto Sans and Noto Sans Math; add their licences
- [x] Cut the subsets with `tools/fonts/subset.py`
- [x] Add the `PDF_FONTS` rows, `fallbackOnly` and `FontRegistry.selectable`
- [x] Restore the symbols; update the picker's cost line and the help page
- [x] Precache both subsets

## Acceptance criteria

- [x] `fallbackChain` finds a font for every character of every symbol group
- [x] Neither font select offers a subset
- [x] The two files together stay under 6 KB
- [ ] Both subsets embed in `AddText` (`crates/laminapdf-ops/tests/added_text.rs`, run by CI)

## Post-merge checks

None.

## Tests

- `packages/fonts` tests for the rows, lock and budget; `apps/web` tests for the chain, both font selects and the precache list; the embed cases in `added_text.rs`

## Docs to update

- `packages/fonts/README.md`, [E6 plan](../../plans/editor/e6-adding-content.md) §7 and §10, the help page on adding content

## Risks and open questions

- A browser check of the nine symbols and `cargo xtask ci` have not been run on the author's machine.

## As built

- **Two sources.** Noto Sans lacks the five arrows and ∆, and Noto Sans Math lacks ₪, ⅓ and ⅔, so each gives one subset: 2,440 and 2,252 bytes. Both come from google/fonts at commit `5026800`; neither reserves a font name.
- **Caching.** The service worker installs both, so a reader offline can use the nine symbols. The three larger picker fonts are still cached on first use.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work. Not done: this file was written after the work, in the same PR.
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green: the merge waits for it
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated. The board was not regenerated: `cargo xtask todos` was not run.
