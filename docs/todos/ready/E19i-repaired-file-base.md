# E19i — Rewrite a repaired file once, not on every edit

| Field | Value |
| --- | --- |
| ID | `E19i` |
| Status | `ready` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19f](../done/E19f-redraw-decision.md) |
| ADRs | Follows [0007](../../decisions/0007-save-planner.md) |
| Branch | `perf/e19i-repaired-file-base` |
| PR title | `perf(viewer): rewrite a repaired file once before its first edit` |
| Size | M (200–400) |
| PR | — |

## Goal

A file that opened repaired, or that has no base the planner can append to (`RepairedBase`, `NoBase` in `crates/laminapdf-save/src/planner.rs`), takes a full rewrite on every redraw: each edit writes the whole file again. On entering an editing mode, such a file is rewritten in memory once, and that copy becomes the base the redraws append to. The owner approved this on 2026-12-09 (E19f, option 4).

## Context

- `crates/laminapdf-save/src/planner.rs`: the rewrite reasons; `document.rs`: `adopt_copy`, which rebases a document onto a copy it wrote
- The redraws in `packages/viewer/src/worker/edit.ts` and `crates/laminapdf-desktop-engine/src/edit.rs`
- E19f's harness case `repaired` (`packages/viewer/perf/fixtures.ts`): a file whose `startxref` points nowhere

## Scope

**In scope**

- On the first edit of a file that would take a full rewrite, rewrite it once in memory and draw every later edit as a revision appended to that copy
- The web and the desktop
- The harness's `repaired` figures before and after, in the PR

**Out of scope** (and which todo covers it)

- What a save writes: a repaired file's save stays a full rewrite, as the planner decides
- The drawing copy itself: [E19h](../ongoing/E19h-redraw-copy.md)

## Tasks

- [ ] Decide where the once-rewritten base lives: rebased with `adopt_copy`, which marks it saved, or a base kept for drawing only
- [ ] Rewrite once before the first redraw of such a file, on the web and the desktop
- [ ] Record the harness's `repaired` figures before and after

## Acceptance criteria

- [ ] The second and later edits on a repaired file append a revision instead of rewriting the file
- [ ] The file's unsaved state, undo history and the save that follows are unchanged from today
- [ ] The `repaired` redraw in the harness is no slower than the 1 MB file's first edit after the first edit

## Post-merge checks

None.

## Tests

- A viewer worker test that a repaired file's second redraw is appended, not a full rewrite
- The same in the desktop engine's tests

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness)

## Risks and open questions

- **`adopt_copy` marks the copy saved.** Used as is, the reader would show no unsaved changes after the rewrite, and undo would lose the open file. A drawing-only base avoids that, at the cost of one more base to keep.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
