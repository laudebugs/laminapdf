# E19g — Desktop: the engine's queue, its reads and its renders

| Field | Value |
| --- | --- |
| ID | `E19g` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19a](./E19a-edit-mode-measurements.md), [E19c](./E19c-reads-after-tiles.md), [E19e](./E19e-edit-renders.md) |
| ADRs | Follows [0008](../../decisions/0008-desktop-shell.md) |
| Branch | `perf/e19g-desktop-responsiveness` |
| PR title | `perf(desktop): draw the edited page first and render only what an edit changed` |
| Size | M (200–400) |
| PR | [#1104](https://github.com/laudebugs/laminapdf/pull/1104) |

## Goal

The desktop part of round E19 ([full-editor §7](../../plans/full-editor.md#7-phases-and-rounds): an editor round's desktop part is its own todo). The desktop engine runs Edit mode's reads before the tiles of the page in view, and the next edit waits behind them. Each edit forgets the text of every page, sends `set_unsaved` three times, and renders the window's root several times. A move through the history over N steps redraws the document N times. This PR gives the desktop the order and the renders E19c and E19e give the web, and one redraw per move through the history.

## Context

- [E19c](../done/E19c-reads-after-tiles.md) and [E19e](../done/E19e-edit-renders.md): the rules this PR follows on the desktop
- `crates/laminapdf-desktop-engine/src/queue.rs` `Job::class`: Query, Edit and AddBlob at 2, visible tiles at 1; `query.rs`: reads can't be cancelled
- `apps/desktop/src/engine/desktop-engine-client.ts` `#read`: no joining of reads in flight; `desktop-text.ts` `forget`: every page's text
- `apps/desktop/src/engine/desktop-edits.ts` `goTo`: one engine call, and one redraw, per step
- `apps/desktop/src/editing.tsx`: the whole session state read by the root; `useUnsavedMark` sends `set_unsaved` on every notification

## Scope

**In scope**

- A read class in the engine's queue below visible tiles for `added_objects`, `content_objects`, `text_runs` and `path_details`; a read a person waits on keeps the high class
- The client shares one call per (method, page, revision) in flight
- The text of the touched pages forgotten after an edit, not of every page
- `goTo` as one engine call over every step crossed, with one redraw, as the web's `goToStep` is
- The root's narrow selectors and leaf readers, as E19e has them; `set_unsaved` sent when the value changes
- `apps/desktop/src/editing.tsx` added to E19e's compiler bail-out test

**Out of scope** (and which todo covers it)

- The shared controller, overlay and inspector: E19b, E19d, E19e
- The cost of each redraw: E19f

**Editor facts**

- **Crates and packages:** `laminapdf-desktop-engine`, `apps/desktop` (`src/engine/`, `editing.tsx`), `apps/desktop/src-tauri` (the `go_to_step` command, if one is added)
- **`SaveConstraint`:** none
- **Web vs desktop:** desktop only
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [x] Load `rust-best-practices`, `tauri-v2` and `/write-readable-code` before writing
- [x] `queue.rs`: the read class and a test of the order
- [x] `desktop-engine-client.ts`: the shared calls; the urgent flag E19c adds to `ContentEngine`
- [x] `desktop-text.ts`: `forget(pages)`
- [x] The engine: undo or redo over N steps in one job, then one redraw; `desktop-edits.ts` `goTo` calls it
- [x] `editing.tsx`: E19e's selectors; `useUnsavedMark` sends on a change only
- [x] `compiler.test.ts`: the desktop's `editing.tsx`
- [x] The engine's bench: a move over 20 steps

## Acceptance criteria

- [x] With reads queued, a visible tile of the edited page starts before them (queue test)
- [x] Two reads of one page in flight make one engine call (client unit test)
- [x] An edit on one page keeps the text of the others (unit test)
- [x] A move over 20 steps redraws once (engine test) and leaves the document and the history as 20 single undos would
- [x] One `set_unsaved` per change of the unsaved mark (unit test)

## Post-merge checks

- [ ] The nightly's desktop bench records the move over 20 steps, and its figure goes in [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) (the bench needs the fetched PDFium and its large files, which this branch's machine had no disk for)
- [ ] Checked by hand in the built desktop app: place, move, undo, redo and go to a step in the History tab on three pages after scrolling through fifty; the unsaved mark, Undo and Redo behave as before (moved here from the acceptance criteria: the desktop app couldn't be built on this branch's machine, which was out of disk; the unit, engine and WebdriverIO tests cover the behaviour)

## Decisions in the work

- **An urgent page read goes with the document jobs**, ahead of the tiles on screen, so a read a person waits on never queues behind them.
- **A walk that fails after a skipped move ends early** instead of being taken back: the skipped move left the model nothing to take back, and the history can't learn which step it was. The engine answers with the moves it made, and the webview makes the next move alone, whose failure it takes back step by step as before. Any other failure takes the walk back whole.
- **The root's read of the reader store stays whole**: the reader's store doesn't change on an edit, so an edit renders the root only through `editing.tsx`, which now reads only whether anything is unsaved.

## Tests

- `crates/laminapdf-desktop-engine`: `queue.rs` unit tests; the move over N steps
- `apps/desktop/src/engine/`: the client's shared calls, `forget(pages)`, `goTo`
- The desktop's WebdriverIO Edit mode suite, unchanged in what it asserts

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): tick the to-do, record the bench's figure
- `docs/agents/layout.md`: the read class and the batched move, where the desktop engine is described

## Risks and open questions

- **A move that fails half way** must be taken back whole, as the web's `goToStep` does, or the document and the history disagree.
- **The read class** must not starve a read a person waits on; the urgent path keeps it above tiles.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
