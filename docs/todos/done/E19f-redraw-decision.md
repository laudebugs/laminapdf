# E19f — Decide how an edit reaches the screen once the unsaved work is large

| Field | Value |
| --- | --- |
| ID | `E19f` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19a](../done/E19a-edit-mode-measurements.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md); may write one |
| Branch | `docs/e19f-redraw-decision` |
| PR title | `docs(decisions): how an edit is redrawn when the unsaved work is large` |
| Size | L (400+): the harness's cases, the nightly job the owner chose in #1043, an ADR and three todos |
| PR | [#1066](https://github.com/laudebugs/laminapdf/pull/1066) |

## Goal

Every edit, undo and redo writes all the changes since the last save as one revision and opens the file again in PDFium. This is the redraw, which E19a's harness measures as the reload. E1g and E6f measured that path as fast for rotating a page and for placing one small picture on a fresh file, and since #913 only the first edit hashes the file as last saved. Nobody has measured it when the unsaved work is large: after a placed photograph or an embedded font, on a repaired file, or when a person goes back many steps in the history at once. This todo reads E19a's figures for those cases and decides, with the owner, whether the path stays.

## Context

- `packages/viewer/src/worker/edit.ts` `redraw` and `crates/laminapdf-desktop-engine/src/edit.rs` `redraw`: the save and the reopen
- `crates/laminapdf-save/src/incremental.rs`: the whole overlay written per copy; `planner.rs`: `RepairedBase` and `NoBase` make every redraw a full rewrite
- [E1 plan](../../plans/editor/e1-editing-foundation.md) (the 150 ms budget and why reloading was accepted), [E6 plan §6a](../../plans/editor/e6-adding-content.md#6a-reload-after-a-content-edit-measured-and-gated), [architecture §6](../../plans/architecture.md#6-risks) (the two-parsers risk)
- [E19a](../done/E19a-edit-mode-measurements.md): the twentieth edit and the edit after a placed picture

## Scope

**In scope**

- A table of E19a's figures for: the twentieth edit, an edit after a 2 MB and a 20 MB picture, an edit on a repaired file, the first edit on a 100 MB file
- The decision, as an ADR if the path changes, among the options below
- The todos the decision needs, added to the board

**Out of scope** (and which todo covers it)

- Building the chosen option: the todos this one adds

**The options**

1. **Keep the path.** Right if every case is inside the budget; record the figures and close.
2. **Write only the new edit.** Each redraw appends a revision holding the objects that edit changed, onto the bytes PDFium already has; a save still writes one clean revision from the model. The cost per edit stops growing with the unsaved work. It needs a way for the writer to say what changed since the last redraw copy, and a compaction when the chain grows long.
3. **A redraw copy that skips what only a save needs.** The planner's pass, the signature scan and the metadata stamp run on every copy today. A copy that only PDFium reads needs none of them. Smaller than option 2, and it combines with it.
4. **Rewrite a repaired file once.** On entering an editing mode, a file that would take a full rewrite per edit is rewritten in memory once and that copy becomes the base.

## Tasks

- [x] Add to E19a's scenarios the cases it lacks (the 20 MB picture, a repaired file, the first edit on a 100 MB file), then run them on CI runners. Done: the cases, a breakdown of each redraw, and the nightly job that runs them on CI (#1043, option A); the table is from this Mac until that job's first night
- [x] Write the table and the recommendation; open an issue for the owner's decision (#1067: build option 2)
- [x] Write the ADR if the decision changes the path; add the implementation todos ([ADR 0033](../../decisions/0033-redraw-revisions.md); E19h, E19i, E19j)

## Acceptance criteria

- [x] The figures for every case are in the E19 section of the plan
- [x] The owner's decision is recorded (an ADR, or a note in the plan that the path stays)
- [x] Every chosen option has a todo on the board, and each case above has a baseline in `reload.json`, so it is gated whatever the decision. Done: the todos. Waiting: the baselines need five nights of the new nightly job ([#1068](https://github.com/laudebugs/laminapdf/issues/1068))

## Post-merge checks

None.

## Tests

None: this PR writes no product code.

## Docs to update

- `docs/decisions/` and its README, `docs/agents/decisions.md` if an ADR is written
- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) and its §8 risks

## Risks and open questions

- **Option 2 changes what PDFium reads, never what a save writes**, so no golden of a saved file moves; the ADR must hold to that.
- **Drawing edited pages from our own model** would drop the second parser altogether. The architecture plan defers it, and nothing here needs it; the ADR says so if the table points that way.
- **Who decides:** the owner, from the table.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
