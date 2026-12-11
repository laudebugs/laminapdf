# E19h — A redraw copy that skips what only a save needs

| Field | Value |
| --- | --- |
| ID | `E19h` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19f](./E19f-redraw-decision.md) |
| ADRs | Follows [0007](../../decisions/0007-save-planner.md) |
| Branch | `perf/e19h-redraw-copy` |
| PR title | `perf(save): a redraw copy that skips what only a save needs` |
| Size | M (200–400) |
| PR | [#1120](https://github.com/laudebugs/laminapdf/pull/1120) |

## Goal

Every edit, undo and redo writes a copy of the unsaved changes for PDFium to draw from (`redraw` in `packages/viewer/src/worker/edit.ts` and `crates/laminapdf-desktop-engine/src/edit.rs`). That copy goes through the same `save_copy` as a real save: the planner's pass, the signature scan and the metadata stamp. PDFium never needs any of them. A redraw copy that skips them makes every redraw cheaper; [E19j](../ready/E19j-redraw-revisions.md)'s redraw revisions skip them too, and its compaction falls back on this copy. The owner approved this on 2026-12-09 (E19f, option 3).

## Context

- `crates/laminapdf-save/src/document.rs`: `save_copy` and `write`; `planner.rs`: the plan every copy makes
- The redraws in `packages/viewer/src/worker/edit.ts` and `crates/laminapdf-desktop-engine/src/edit.rs`
- E19f's breakdown (`redrawParts` in `packages/viewer/perf/page/main.ts`): the copy's share of each redraw

## Scope

**In scope**

- A copy mode for drawing only: the same objects and bytes for PDFium, without the plan's warnings, the signature scan or the stamp
- Both redraws use it; a save still uses `save_copy` unchanged
- The harness's redraw figures before and after, in the PR

**Out of scope** (and which todo covers it)

- Writing only the new edit: [E19j](../ready/E19j-redraw-revisions.md) ([ADR 0033](../../decisions/0033-redraw-revisions.md))
- Repaired files' full rewrites: [E19i](../ready/E19i-repaired-file-base.md)

## Tasks

- [x] Find which steps of `write` a drawing copy can skip, and show that PDFium draws the same pages without them
- [x] Add the drawing copy to `laminapdf-save`, the WASM binding and the SDK
- [x] Use it in both redraws
- [x] Record the harness's redraw figures before and after

## Acceptance criteria

- [x] A redraw's copy takes less time in the harness's breakdown on every case where it did save-only work: the first edit on the 1, 10 and 100 MB files (4.2/40.9/412 ms → 0.2/0.3/0.9 ms).
  - The other cases E19f measures are unchanged within noise, since their copy had no save-only work left: the base's hash was already kept after the first copy (#913), and the planner's pass costs under a millisecond on those unsigned files. [E19j](../ready/E19j-redraw-revisions.md) shortens them ([full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness)).
- [x] Every page draws the same as before: the existing render and edit tests pass unchanged
- [x] A save writes the same bytes as before: no save golden changes

## Post-merge checks

None.

## Tests

- A Rust test that a drawing copy and a save copy of the same edits give PDFium the same objects
- The viewer's and the desktop engine's edit tests, unchanged

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness)

## Risks and open questions

- **A signature the edit breaks.** Today the copy overrides it (`invalidateSignatures`). The drawing copy must draw the edit the same way, or the page shows something a save would not write.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
