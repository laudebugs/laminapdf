# E19b — One read of the touched pages after an edit

| Field | Value |
| --- | --- |
| ID | `E19b` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19a](../done/E19a-edit-mode-measurements.md) |
| ADRs | None |
| Branch | `perf/e19b-touched-page-reads` |
| PR title | `perf(content): read only the touched pages after an edit, once` |
| Size | M (200–400) |
| PR | [#1039](https://github.com/laudebugs/laminapdf/pull/1039) |

## Goal

After every edit, Edit mode reads the added objects of the touched page and then of every page it has read this session, and 800 ms later the full object list of all those pages. The work grows with the pages a person has scrolled through, and it runs on the one engine thread that also draws the page. This PR makes an edit read its touched pages once, and nothing else.

## Context

- `packages/content/src/controller.ts`: `#applyNow` refreshes the edit's pages; `#refreshSoon`, subscribed to the edit session, refreshes every key of `#items` when the history's position moves, which every edit does; `#refresh` passes its pages to `#readLater`
- `packages/content/src/originals.ts` and `text-edit.ts`: `read`, `invalidate`, `has`
- `packages/viewer/src/view/viewer.ts` `#remountLayers`: what else an edit reads again
- [E19a](../done/E19a-edit-mode-measurements.md): the worker calls per edit, which this PR lowers

## Scope

**In scope**

- An edit made through the controller refreshes its touched pages once; the session's subscription refreshes only for a step the controller did not make (undo, redo, go to step, another mode's edit), and then only the pages that step names
- Touched pages out of view are marked old, not read: the next press, hover or scroll into view reads them. Pages the step didn't touch are left as they are
- The delayed read of the full object list covers only the touched pages in view

**Out of scope** (and which todo covers it)

- The order of reads and tiles in the engines' queues, and a cache of a page's objects: E19c
- The overlay and React: E19d, E19e
- The desktop's text cache, which forgets every page's text on an edit: E19g

**Editor facts**

- **Crates and packages:** `@laminapdf/content`, `@laminapdf/viewer`
- **`SaveConstraint`:** none
- **Web vs desktop:** the same controller; the desktop's own part is E19g
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [x] Load `/write-readable-code` before writing
- [x] `controller.ts`: tell the controller's own steps from others (the position it expects after its own `apply`), and refresh the pages of every step between the old position and the new one (an undo, a redo or a move to a step crosses one or many)
- [x] `controller.ts`: `#readLater` takes the pages in view; the rest are marked old
- [x] Evict `#items` for pages marked old and far from view, so the map stops growing with the scroll
- [x] Lower the asserted worker-call count from E19a's test

## Acceptance criteria

- [x] One edit on a page causes one `addedObjects` call, whatever the number of pages read before it (unit test over a counting engine, and E19a's asserted count)
- [x] Undo, redo and a move over several steps still show the right objects on every page in view, and a selection on an untouched page survives an edit elsewhere (unit tests)
- [x] A press on a page marked old reads it before it picks (the existing `#stale` path's tests extended)
- [x] Checked in the built web reader by hand: place, move, undo and redo objects on three pages after scrolling through fifty (Chromium, a 60-page file: rectangles on pages 26 and 51 after scrolling to page 53 and back; the move, its undo, the placement's undo and redo on page 51 draw as main does)

## Post-merge checks

None.

## Tests

- `packages/content/test/`: the controller over a fake engine that counts calls

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): tick the to-do, record the figure before and after
- `docs/agents/api-bindings.md` if the engine client's `forget` is described there

## Risks and open questions

- **A step that changed the page list** (insert, delete, move) renumbers the pages: every cached page is dropped then, as now.
- **Another mode's edit** (a comment, a form field) arrives through the same session; the step's pages cover it.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
