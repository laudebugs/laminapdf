# E12h — Apply redactions: cut paths, remove shadings and patterns

| Field | Value |
| --- | --- |
| ID | `E12h` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12g](../done/E12g-draw-graph-and-copy-on-write.md) |
| ADRs | Uses ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12h-paths-shadings-patterns` |
| PR title | `feat(redact): cut paths and remove shadings and patterns under redaction marks` |
| Size | L (400–800) |
| PR | — |

## Goal

The vector part of `ApplyRedactions`, behind the `cfg`: cut paths at each area instead of hiding them, remove shadings and patterns that could draw a picture, and treat soft-mask groups as owners whose content under an area goes.

## Context

- [E12 feature plan §3.4](../../plans/editor/e12-redaction.md#34-paths-shadings-and-patterns-e12h)
- [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do): "Masking with a clip is *not* enough"

## Scope

**In scope**

- Path cutting: subpaths with no point inside stay; stroked subpaths split at the edge (lines exactly, Béziers by de Casteljau); filled subpaths inside go, crossing ones flattened within 0.05 pt and clipped as polygons; a subpath over the budget goes whole
- Shadings: types 2 and 3 stay; types 1 and 4 to 7 meeting an area go whole
- Patterns: the painting operator (fill, stroke or `sh`) that uses a tiling pattern or a type 1 or 4 to 7 shading pattern meeting an area leaves the content; the pattern leaves the resources when E12g's graph shows nothing else draws it
- Soft-mask `/G` groups: content under an area removed as in any owner on the draw path
- E12g copies a form a mark reaches by writing its content into the page; a tiling pattern's cell and a soft mask's group can't be written there, so they need copies as objects of their own (one per use, the original left to the draw graph: add each replaced object to the `originals` that `settle` in `redaction/apply/graph.rs` takes). Until then text in them under a mark is neither removed nor refused

**Out of scope** (and which todo covers it)

- Images: [E12k](E12k-image-pixels.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Path cutting and polygon clipping
- [ ] Shadings and patterns
- [ ] Soft-mask groups
- [ ] Fixtures: `path-signature.pdf`, `path-background.pdf`, `shading-mesh.pdf`, `pattern-tiling.pdf`, `smask-group.pdf` (plan §10)

## Acceptance criteria

- [ ] No path point or control point lies inside an area after applying, and `path-background.pdf`'s fill still draws outside the area
- [ ] Rendered with the overlay stream left out (hayro and PDFium), each area shows only the page background
- [ ] A removed pattern or shading is no longer reachable unless drawn where no area reaches
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit per case; golden outputs of the fixtures; the `redact` fuzz target covers paths

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.4
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- Polygon clipping of self-intersecting fills is where bugs hide; a fill the clipper can't handle goes whole (fail closed)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
