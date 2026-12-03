# E12a — Redaction: feature plan

| Field | Value |
| --- | --- |
| ID | `E12a` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7c](./E7c-content-ir.md), [E11a](./E11a-security-and-sanitisation-feature-plan.md) |
| ADRs | Follows ADR 0005, 0006, 0007 |
| Branch | `docs/e12a-redaction-feature-plan` |
| PR title | `docs(editor): E12 feature plan (redaction)` |
| Size | S (docs only: no code; about 330 lines of plan and the round's todo files) |
| PR | [#965](https://github.com/laudebugs/laminapdf/pull/965) |

## Goal

The short feature-plan PR that opens round E12 ([full-editor §E12](../../plans/full-editor.md#e12-redaction)): mark/review/apply redaction with Redact annotations, removal of text glyphs (resisting glyph-position leaks), vector paths and image pixels, scrubbing of every non-content layer, full rewrite, a verification report, pattern search, and leak tests across four extractors. It fixes the op list, test plan, fixtures and PR stack before any code, as every editor round requires ([full-editor §7](../../plans/full-editor.md#7-phases-and-rounds): "each starts with a short feature-plan PR").

## Context

- [Hacker News research R2](../../research/hacker-news/pdf-users-on-hacker-news.md#r2-ship-real-redaction-and-catch-fake-redaction-in-any-file): redaction comments rose from 2.8 to 8.0 per 1,000 editor comments in 2023–26; earlier revisions leak through incremental saves; [T2a](../done/T2a-covered-text-flag.md) and [T2b](../done/T2b-check-failed-redactions.md) detect failed redactions in other people's files
- [full-editor §E12](../../plans/full-editor.md#e12-redaction): the round as planned (ships, crates, save, web vs desktop)
- [06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) and [06 §7](../../research/pdf/06-feature-inventory.md#7-difficulty-map): mechanism and difficulty of each operation in scope
- [full-editor §3](../../plans/full-editor.md#3-tracking-the-capability-matrix) and [§5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round): capability-matrix statuses and the requirements every round meets
- [ADR 0006](../../decisions/0006-op-log-and-undo.md) §1 and [ADR 0007](../../decisions/0007-save-planner.md) §2: how each op is classified and how the planner gates it
- [ADR 0018](../../decisions/0018-test-strategy.md): test tiers the plan must assign (golden, corpus, differential, fuzz)
- [04 §10 Redaction](../../research/pdf/04-interactive-security.md#10-redaction)
- [editing notes §6](../../research/architecture/notes/editing-architecture.md#6-signatures-and-redaction-implications-for-the-architecture)

## Scope

**In scope**

- The feature plan `docs/plans/editor/e12-redaction.md`
- Capability-manifest rows for the round's operations
- Adjustments to the E12 implementation todos (split, merge, dependency fixes)

**Out of scope** (and which todo covers it)

- Any code: each implementation todo of the round

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction; `G.07` search sensitive content to redact
- **Crates and packages:** (planned for the round) `laminapdf-content` removal of glyphs, pixels and paths; scrubbing of every other layer
- **`SaveConstraint`:** (round summary from the plan; the feature plan details it per op) `RequiresRewrite`, no prior revisions kept
- **Web vs desktop:** identical
- **Server features:** none
- **Capability-matrix rows to flip:** none flipped here; rows added with status `unsupported` and the round as target

## Tasks

- [x] Create `docs/plans/editor/e12-redaction.md` (Status: Draft) with: goal; the operations in scope by inventory ID (`G.06`, `G.07`) and the target status of each; for each op its `Op` variant name, payload sketch (by `LaminaPdfId`, no ambient inputs), `ModificationClass` and `requires_rewrite`
- [x] Describe model and crate changes (new typed views, new modules, public API in `laminapdf` and `@laminapdf/sdk`), and the UI tools/panels in `@laminapdf/ui`
- [x] Write the `SaveConstraint` table for the round: behaviour on `Free`, `AppendOnly` (DocMDP P1/P2/P3, FieldMDP), `RequiresRewrite` and `Conflict`, and the UI warnings
- [x] List web vs desktop differences through `Platform` capability flags, and any server feature (off by default, opt-in, what leaves the device)
- [x] List fixtures to add (with provenance and licence in `fixtures/README.md`), and the test plan per op: unit, golden, round-trip (lamina, pdf.js, PDFium, qpdf), differential, fuzz, Playwright and WebdriverIO e2e
- [x] Add the round's rows to `docs/capabilities/manifest.toml` with `target round = "E12"` and status `unsupported` until each implementation PR flips them
- [x] Confirm or adjust the round's implementation todos in `docs/todos/ready/` (E12b onwards): split or merge them so each stays one reviewable PR (≤ ~1,500 lines), and keep their `Depends on` explicit
- [x] Answer or assign an owner to each open question below; record decisions in the feature plan
- [x] Index the new plan in `docs/plans/README.md` and link it from [full-editor §E12](../../plans/full-editor.md#e12-redaction)

## Acceptance criteria

- [x] The plan lists every operation in scope by inventory ID with an `Op` name, class and target status
- [x] The `SaveConstraint` table covers Free, AppendOnly (P1/P2/P3), RequiresRewrite and Conflict
- [x] Every implementation todo of the round is linked from the plan and each has explicit dependencies
- [x] `docs/capabilities/manifest.toml` has a row per op with `target round = "E12"`; `cargo xtask capabilities` regenerates without error
- [x] Each open question below is answered or has a named owner and a deadline round

## Post-merge checks

None.

## Tests

Docs only: the link checker passes; `cargo xtask capabilities` (from `X2`) accepts the new manifest rows.

## Docs to update

- `docs/plans/README.md` index
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- Glyph-position leak mitigation: the fixed placeholder advance, with no opt-out, decided by the owner on 2026-12-03 ([#966](https://github.com/laudebugs/laminapdf/issues/966); plan §3.2, §12)
- Partially covered glyphs: any intersection of positive area (plan §3.1, §12)
- The plan's location: `docs/plans/editor/`, as E1 to E11 use (plan §12)

## As built

- **The plan:** [E12 redaction](../../plans/editor/e12-redaction.md), indexed in `docs/plans/README.md` and linked from full-editor §E12.
- **Ops:** `MarkRedaction` (class `Annotation`, incremental) and `ApplyRedactions` (class `Document`, barrier, `requires_rewrite`), plus the reads `redaction_marks`, `redaction_selection`, `find_sensitive` and `verify_redactions` (plan §2). Review reuses `SetReviewState`; editing a mark reuses `UpdateAnnot`.
- **Capability rows:** G.06 and G.07 already carried `round = "E12"` (target `round-trip`, status `unsupported`) in `docs/capabilities/manifest.toml` since X2, so the manifest needed no change; `cargo xtask capabilities --check` passes.
- **Todos:** E12c and E12d split into eight: E12c (text), E12g (copy on write along the draw path and pruning), E12h (paths, shadings, patterns), E12k (image pixels), E12d (annotations, fields, actions, scripts), E12l (metadata, attachments, catalog layers), E12m (fonts and tags) and the completion in three: E12i (verification and the report), E12n (the save-time scan, the rewrite, `/ID[0]`) and E12o (ungating, library parity); E12j is the apply dialog and report. E12e waits on E12j, E12f and E18g on E12o (plan §9).
- **Open questions:** on 2026-12-03 the owner decided both questions the plan referred: the fixed placeholder advance across the visual line, with no opt-out ([#966](https://github.com/laudebugs/laminapdf/issues/966)), and a fresh random `/ID[0]` on a redaction save ([#967](https://github.com/laudebugs/laminapdf/issues/967)). Partially covered glyphs: any intersection, decided in the plan (§3.1). [#926](https://github.com/laudebugs/laminapdf/issues/926) follows #966 in E12c. On [#927](https://github.com/laudebugs/laminapdf/issues/927) the owner decided the same day to edit a shared form only when every place that draws it hides the text, and otherwise to keep and report the text. That rule is not built yet.
- **Review round 1** (two reviews of `ed747b545`): the gate became a compiler `cfg`; copy on write became recursive with document-wide pruning (E12g); the placeholder now covers the whole visual line, justified lines and area marks; the report holds terms as ordinals only and lives in the overlay; the save scans the bytes it writes; the render check leaves the overlay out; terms are split, whole-word and confirmed in the apply dialog, with an "Unmarked copies" row; the scrub table gained actions, XMP thumbnails, `/PieceInfo` removal, attachments wherever they sit, form option and caption keys, catalog layers, templates and `/DSS`; `/ID[0]` got its own decision; Type 1 fonts are cut; a crate and package section was added; E12g and E12d were split further.
- **Review round 2** (`60a83cc0b`): terms default to whole stretches per line, with single words offered, short terms matched as exact values, CJK and Thai matched as substrings, partly covered words widened, and unsearched terms acknowledged; the byte scan leaves accepted visible copies to the verify rows, reads decoded names, and runs on the rewrite before signing; centred, right-aligned and right-to-left lines are re-anchored and the line move stops at a column gap; the save recomputes a stale report, so `verify_redactions` stays a pure read; page templates holding a term are removed; E12i split into E12i, E12n and E12o; the ZIP reader named; the buffered save's desktop and web behaviour said; the gate's safety and its clippy step said; `Tr` 3 text over images isn't snapped.

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
