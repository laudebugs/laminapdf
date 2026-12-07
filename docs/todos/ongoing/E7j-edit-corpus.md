# E7j — Edit-corpus tests and E7 round close

| Field | Value |
| --- | --- |
| ID | `E7j` |
| Status | `ongoing` |
| Plan | [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [E7g](../done/E7g-search-and-replace.md), [E7h](../done/E7h-vector-clipping-masks.md), [E7i](../done/E7i-structure-and-conformance-maintenance.md) |
| ADRs | Implements ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `test/e7j-edit-corpus` |
| PR title | `test(content): edit corpus with region-limited render diffs` |
| Size | M (200–600) |
| PR | [#1003](https://github.com/laudebugs/laminapdf/pull/1003) |

## Goal

A corpus of real documents with scripted edits (text change, image replace, path recolour, delete) where the rendered output must be identical except in the edited regions (masks), in PDFium, pdf.js and hayro; plus a list of documents lamina refuses to edit (read-only fallback) with reasons; then verify E7 rows.

## Context

- [full-editor §8](../../plans/full-editor.md#8-risks) risks: "corpus of real edits; never break files we can't edit"

## Scope

**In scope**

- Corpus (licensed, provenance)
- Edit scripts as op lists (ADR 0006 JSON)
- Masked diff harness
- Nightly lane

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Crates and packages:** tests
- **`SaveConstraint`:** no new save behaviour beyond the round's: incremental on `Free`; struct tree and MCIDs maintained; PDF/A/UA claims re-checked on save
- **Web vs desktop:** n/a
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** verifies E7 rows

## Tasks

- [x] Corpus: the external qpdf corpus (provenance in `fixtures/corpus/`), 639 files
- [x] Scripts: generated per file, the same way every run, so not committed (`fixtures/edit-corpus/` holds only the expected outcomes)
- [x] Harness: `edit_corpus` example and `cargo xtask edit-corpus`; PDFium and hayro (pdf.js has no render adapter here)
- [ ] Capability check: classify the files `expected.json` marks UNEXAMINED (73 at first; 70 now classed as a text box estimate that is off, a Type 3 font, or a hayro difference; 3 left: issue19176, bug_757705, bug_1151216) (a box a few pixels too small, a renderer difference or a product bug), fix or explain each, then verify the E7 rows. The harness already found and fixed one bug (docs/bugs/font-name-through-reference)

## Acceptance criteria

- [ ] Suite green when run locally on the full corpus (summary in the PR)
- [ ] pdf.js renders no page here (no adapter): the criterion is met for PDFium and hayro only; decide whether to add pdf.js or amend this todo
- [ ] No file in the corpus is corrupted by an attempted edit (qpdf `--check`, opens in all three renderers)

## Post-merge checks

- [ ] The suite is green in the first scheduled nightly run on `main` (link it in a follow-up PR or the done todo)

## Tests

The suite itself.

## Docs to update

- `fixtures/README.md`
- [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
