# E19j — Redraw revisions: each redraw appends only what changed

| Field | Value |
| --- | --- |
| ID | `E19j` |
| Status | `ready` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19h](../ongoing/E19h-redraw-copy.md), [E19i](./E19i-repaired-file-base.md) |
| ADRs | Implements [0033](../../decisions/0033-redraw-revisions.md); follows [0007](../../decisions/0007-save-planner.md) |
| Branch | `perf/e19j-redraw-revisions` |
| PR title | `perf(save): each redraw appends only what changed since the last one` |
| Size | L (400+) |
| PR | — |

## Goal

After a 20 MB picture is placed, every later edit writes the picture again before the page can be drawn: 83 ms of copy per edit, and the page drawn 205 ms after the release (E19f). [ADR 0033](../../decisions/0033-redraw-revisions.md) makes each redraw append only the overlay entries changed since the last redraw, chained onto the bytes PDFium already has. A redraw then costs what its edit costs.

## Context

- [ADR 0033](../../decisions/0033-redraw-revisions.md): the decision and its limits
- `crates/laminapdf-save/src/incremental.rs`: the writer that appends the whole overlay today; `crates/laminapdf-cos`: the overlay
- `packages/viewer/src/worker/edit.ts` `redraw` and `reopen`, and `crates/laminapdf-desktop-engine/src/edit.rs` `redraw`
- E19f's harness cases (`--only redraws` and Edit mode's run in `packages/viewer/perf/`): the before and after

## Scope

**In scope**

- A mark on the model's overlay, and a writer that appends the entries changed since it, with `/Prev` to the previous redraw revision
- Undo and redo: entries they restore or free are in the next revision
- Compaction past a limit set from the harness's figures, and a new chain after a save
- The web's worker and the desktop's engine
- The harness's redraw and Edit mode figures before and after, in the PR

**Out of scope** (and which todo covers it)

- The save-only steps a redraw skips: [E19h](../ongoing/E19h-redraw-copy.md), which this builds on
- Repaired files' bases: [E19i](./E19i-repaired-file-base.md)

## Tasks

- [ ] The overlay mark and the "changed since" writer in `laminapdf-save`, with Rust tests
- [ ] Bind it in `laminapdf-wasm` and the SDK
- [ ] The web's redraw keeps the chain and compacts it
- [ ] The desktop's redraw does the same
- [ ] Set the compaction limit from the harness; record the figures before and after

## Acceptance criteria

- [ ] An edit after a 20 MB picture draws within the 150 ms budget in the harness
- [ ] The twentieth edit, undo and redo, and History's jumps draw the same pages as the whole-overlay copy: a test compares the two renders
- [ ] No save golden changes, and no redraw revision ever reaches a save, a download or a share
- [ ] Each new figure has a baseline in `reload.json` once the nightly has recorded five runs

## Post-merge checks

- [ ] The nightly's `viewer-perf` job shows the picture cases inside the budget on CI

## Tests

- Rust: a chain of redraw revisions and a whole-overlay copy give PDFium the same objects, through edits, undo, redo and compaction
- A viewer worker test and a desktop engine test that a second redraw appends only its edit's objects

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness); [ADR 0007](../../decisions/0007-save-planner.md) §5 gains a pointer to ADR 0033

## Risks and open questions

- **A freed object PDFium cached.** PDFium reads the chain afresh on each reopen, so nothing it held survives; the render comparison test guards it.
- **Memory.** The chain holds every redraw revision until compaction; the limit bounds it.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
