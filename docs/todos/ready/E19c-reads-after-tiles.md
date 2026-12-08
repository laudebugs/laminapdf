# E19c — The edited page draws before the editor's reads

| Field | Value |
| --- | --- |
| ID | `E19c` |
| Status | `ready` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [E19a](./E19a-edit-mode-measurements.md), [E19b](./E19b-touched-page-reads.md) |
| ADRs | None |
| Branch | `perf/e19c-reads-after-tiles` |
| PR title | `perf(viewer,desktop): draw the edited page before Edit mode's reads` |
| Size | M (200–400) |
| PR | — |

## Goal

Both engines run one call at a time, and both rank Edit mode's reads above the tiles of the page in view. So after an edit the worker interprets pages for the inspector while the person waits for the pixels. This PR draws first: the reads that follow an edit queue behind visible tiles, repeat reads of one page share one call, and a page's objects are read once per revision.

## Context

- `packages/viewer/src/client.ts` `call`: a call that names no priority runs at `PRIORITY.document` (4), above `visible` (3); `addedObjects`, `contentObjects`, `textRuns` and `pathDetails` name none
- `packages/sdk/src/worker/server.ts`: the queue's priorities and its `key` coalescing
- `crates/laminapdf-desktop-engine/src/queue.rs` `Job::class`: Query, Edit and AddBlob at 2, visible tiles at 1; `query.rs`: reads can't be cancelled
- `crates/laminapdf/src/content.rs` `content_ir` and `laminapdf-ops/src/content/text.rs`: every read interprets the page again; `Document::bump` clears the caches on every edit
- `apps/desktop/src/engine/desktop-engine-client.ts` `#read`: no dedupe

## Scope

**In scope**

- Web: Edit mode's reads take a priority and a key (page and edit revision), so they queue behind the tiles and repeats share one call
- Desktop: a read class below visible tiles for the same calls; the client joins reads in flight for one page
- A read a person waits on (a press on an unread page, the plan of typed text) keeps the high priority
- The façade keeps a page's content IR for the revision it was read at, so `content_objects`, `text_runs`, `path_details` and `plan_edit_text` of one page interpret it once between edits

**Out of scope** (and which todo covers it)

- Which pages are read: E19b
- The cost of the edit call itself: E19f

**Editor facts**

- **Crates and packages:** `@laminapdf/viewer`, `@laminapdf/content` (`ContentEngine`'s `urgent` flag, the controller), `@laminapdf/sdk` (worker client options only), `laminapdf` (façade), `laminapdf-desktop-engine`, `apps/desktop`
- **`SaveConstraint`:** none
- **Web vs desktop:** the same rule in two queues
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Load `rust-best-practices`, `tauri-v2` and `write-readable-code` before writing
- [ ] `client.ts`: the four reads pass a `key` and a priority at the `visible` level, after the tiles of that level; `ContentEngine` gains an `urgent` flag the controller sets on a press
- [ ] `queue.rs`: the class for follow-up reads; a test of the order
- [ ] `desktop-engine-client.ts`: one promise per (method, page, revision) in flight
- [ ] `laminapdf/src/content.rs`: the IR cached per page, dropped for the pages an edit touched (not by `bump` for all)
- [ ] Check the wasm size budgets (`cargo xtask size` in CI)

## Acceptance criteria

- [ ] With reads queued, a visible tile of the edited page starts before them on both engines (queue tests)
- [ ] Two reads of one page between edits interpret the page once (a counting test in the façade)
- [ ] E19a's edit-to-sharp-pixels figure with Edit mode on is within 20 % of the bare viewer's reload figure on the 100-page file
- [ ] A press on an unread page still picks within one read (unit test: the urgent path)

## Post-merge checks

- [ ] The nightly's edit-mode figures after merge, against the ones before

## Tests

- `packages/viewer/test/`: the priority and key of each read
- `crates/laminapdf-desktop-engine`: `queue.rs` unit tests
- `crates/laminapdf`: the cache's hit, and its drop on an edit, an undo and a redo

## Docs to update

- `docs/agents/api-bindings.md`: the reads' priority
- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): tick the to-do, record the figures

## Risks and open questions

- **A stale cached IR is a wrong edit.** The cache key is the document's revision counter for the page, and undo and redo drop it too; `content-object-stale` stays the backstop.
- **The cache costs memory** on pages with many objects. Keep the pages in view and their neighbours, as the controller does.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `write-readable-code` skill's readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
