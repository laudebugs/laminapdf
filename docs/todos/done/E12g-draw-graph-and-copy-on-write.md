# E12g — Apply redactions: copy on write along the draw path, and pruning

| Field | Value |
| --- | --- |
| ID | `E12g` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](./E12c-apply-content-removal.md) |
| ADRs | Uses ADR 0022 §3; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12g-draw-graph` |
| PR title | `feat(redact): copy on write along the draw path and prune what nothing draws` |
| Size | L (400–800) |
| PR | [#989](https://github.com/laudebugs/laminapdf/pull/989) |

## Goal

Make removal reach every owner a mark draws through, and make sure no original survives. Every owner on a mark's draw path (page → form → form, a pattern cell, a Type 3 glyph procedure, a soft mask's group) is copied for that use (annotations meeting an area go whole in E12d, so their appearances are never edited, only checked for other users); a page that shares its `/Resources` or `/Contents` with another gets its own copy first; then a document-wide graph of what is actually drawn decides which originals and resources leave every dictionary that names them. Without this, the full rewrite keeps a replaced form reachable through a shared resource dictionary.

## Context

- [E12 feature plan §3.3](../../plans/editor/e12-redaction.md#33-the-draw-graph-copy-on-write-and-pruning-e12g)
- ADR 0022 §3 (copy on write for what is shared); E11h's in-place form edit, which redaction must not repeat
- [#927](https://github.com/laudebugs/laminapdf/issues/927): the sanitiser's hidden text inside forms. The owner decided on 2026-12-03 to edit a shared form only when every place that draws it hides the text, and otherwise to keep the text and report it; not built yet

## Scope

**In scope**

- Recursive copy on write along the draw path, with fresh resource names in each parent copy; a form drawn twice on one page copied per `Do`
- Shared `/Resources` and `/Contents` split for the page with a mark only
- `redaction_selection` and text removal (E12c) extended into the copies, so marks reaching into forms, patterns, Type 3 procedures and soft-mask groups no longer fail with `redaction-incomplete`; the graph also decides whether a removed annotation's appearance streams are still drawn elsewhere
- The draw graph: every `Do`, pattern, shading, Type 3 procedure, soft mask and annotation appearance from every page; replaced originals and undrawn resources removed from every dictionary unless still drawn where no area reaches
- The reachability check: no pre-apply version of an edited object reachable from the trailer
- PostScript XObjects on an edited owner dropped

**Out of scope** (and which todo covers it)

- Paths, shadings, patterns' own removal rules: [E12h](../ready/E12h-paths-shadings-patterns.md); images: [E12k](../ready/E12k-image-pixels.md)
- The sanitiser's rule for hidden text inside forms (#927): a follow-up

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Copy on write along the draw path. Built for forms (page → form → form, one copy per `Do`, written into the page's content with fresh resource names; plan §3.3 "As built"). Not built: pattern cells and soft-mask groups, which [E12h](../ready/E12h-paths-shadings-patterns.md) edits (their text is neither removed nor refused until then), and Type 3 glyph procedures, which stay refused until [E12m](../ready/E12m-fonts-and-tags.md) cuts them
- [x] Shared `/Resources` and `/Contents`: E12c's `PageContentWriter` already wrote the marked page's own copies; the fixtures pin it
- [x] Draw graph
- [ ] Pruning: every replaced original leaves every dictionary that names it; resources nothing draws leave the marked pages' own resources only, the rest in [#991](https://github.com/laudebugs/laminapdf/issues/991)
- [x] Reachability check
- [x] Fixtures: `form-shared.pdf`, `form-nested.pdf`, `resources-shared.pdf`, `contents-shared.pdf` (plan §10)
- [x] PostScript XObjects on an edited page dropped

## Acceptance criteria

- [x] On each fixture, a page without a mark renders and extracts exactly as before (its glyphs, its content and every object its resources name compared), and the page with one has no glyph left in its areas
- [x] No pre-apply version of an edited form or content stream is reachable from the trailer after the apply (no pattern or procedure is edited yet)
- [x] A form drawn both under a mark and on an unmarked page keeps the original for the unmarked page only
- [x] Undo restores the snapshot and the next save is byte-identical to a save that never applied (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit per sharing case; the `redact` fuzz target covers nested forms. Built: `crates/laminapdf-ops/tests/redaction_draw_graph.rs` (each sharing case, width pairs inside a form and a nested form, refusals, the graph's keep and drop cases, undo). The fuzz target is [E12r](../ongoing/E12r-redact-fuzz-and-differential.md)'s

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.3
- `docs/agents/api-reading-and-editing.md`: the draw graph
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- The graph walks every page; it shares E11d's work budget, and running out fails the op (fail closed). Reading only the pages that can reach an original: [#992](https://github.com/laudebugs/laminapdf/issues/992)

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
