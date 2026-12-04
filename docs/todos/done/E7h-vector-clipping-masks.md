# E7h — Vector path editing, fills, strokes, clipping paths and masks

| Field | Value |
| --- | --- |
| ID | `E7h` |
| Status | `done` |
| Plan | [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [E7d](../done/E7d-select-transform-existing.md), [E7k](../done/E7k-select-transform-ui.md) |
| ADRs | Implements ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e7h-vector-clipping-masks` |
| PR title | `feat(content): edit vector paths, clipping and masks` |
| Size | L (600–1,500) |
| PR | [#994](https://github.com/laudebugs/laminapdf/pull/994) |

## Goal

Edit existing paths (points, fill/stroke colour, width, dash), edit or remove clipping paths and soft/image masks on objects.

## Context

- **Design (Paper):** [A05 Select and transform existing objects](../../design/paper/add-edit-content.md#a05-select-and-transform-existing-objects). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [02 §5 Paths](../../research/pdf/02-imaging-model.md#5-paths)
- [02 §7.2 Masking](../../research/pdf/02-imaging-model.md#72-masking)

## Scope

**In scope**

- `EditContent` variants `EditPath { object, path }`, `SetPaint { object, fill, stroke, line }`, `SetClip { object, clip }`, `RemoveMask { object }` ([E7 plan](../../plans/editor/e7-editing-existing-content.md) §2.1)
- A05's Edit points inspector and Bézier handles, on E7k's selection

**Out of scope** (and which todo covers it)

- Desktop evidence for `B.07` and `B.11`: the desktop app shows the same reader, and no desktop spec drives Edit mode over what a file had yet (as for E7k's rows), so those two rows stay `—` on `desktop`. A desktop todo covers the Edit-mode scenario

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `B.07` edit vector paths, fills, strokes; `B.11` clipping paths and masks
- **Crates and packages:** `laminapdf-content`, `@laminapdf/ui`
- **`Op` variants:** `EditContent` variants `EditPath`, `SetPaint`, `SetClip`, `RemoveMask` (class `Content`)
- **`SaveConstraint`:** `Free` → incremental. Signed: class `Content` is a DocMDP violation at every certification level (ADR 0007 §2: P1 allows no changes; P2 allows only form filling, page templates and signing; P3 adds annotations) → blocked unless the user confirms invalidating the named signatures (ADR 0007 §3 override). With approval signatures only (no certification): `AppendOnly`, an incremental update that keeps their `/ByteRange` intact; a violation only when it changes a field locked by FieldMDP/`/Lock` (the signature panel, E10h, reports the later content change)
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `B.07` → `round-trip` (core, pdf, web, desktop); `B.11` → `round-trip` (core, pdf, web, desktop)

## Tasks

- [x] IR edits
- [x] UI
- [x] Tests

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Property tests: for every new op, apply then undo leaves the overlay empty and the next save is byte-identical to the previous one (ADR 0006 §3); redo re-applies the same bytes
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug
- [x] Round-trip: open → op → save → reopen in lamina, pdf.js and PDFium preserves the change and everything else (page count, outline, annotations, fields, struct tree facts in `expected.json`); `qpdf --check` is clean
- [x] Render diffs confined to edited objects

## As built

- **Content crate** (`laminapdf-content/src/edit/vector.rs`): `VectorPath`, `PaintChange`, `ObjectPaint`; edit a path's points, paint, clip (add or release) and soft mask on the IR.
- **Ops** (`laminapdf-ops/src/content/vector.rs`): `EditContent` variants `EditPath`, `SetPaint`, `SetClip`, `RemoveMask` (class `Content`), wire types `PathOutline`, `PathStep`, `PaintSetting`, `LineSetting`; frozen samples `fixtures/ops/v1/{edit-path,set-paint,set-clip,release-clip,remove-mask}.json`. `RemoveMask` on an image copies the image without its mask, so another page that draws it keeps the mask.
- **Library:** `Document::path_details`, `PageObject.clipped`/`masked`; WASM `pathDetails`; SDK `doc.content.pathDetails`; the `edit_vector` example (Rust and TypeScript, byte golden) and the recipe.
- **Reader** (`apps/web/src/content/`): `edit-points.ts` (anchors, Bézier handles, add, delete, smooth/corner; Node tests), `Originals` (points state, drags, paint, releases), layer marks, the inspector's Edit points, Fill/Outline/Line, Release clipping and Release mask, and the context menu entries.
- **Release clipping** removes clipping paths, so later ordinals move; the pick ends instead of guessing.
- **Not met:** desktop evidence for `B.07` and `B.11` (see Scope). Deviation: Edit points does not offer cut, copy or duplicate; Delete removes the point while points are edited.

## Post-merge checks

None.

## Tests

- Render diffs
- e2e

## Docs to update

- User help
- [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
