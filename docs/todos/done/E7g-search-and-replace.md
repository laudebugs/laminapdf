# E7g — Search and replace across the document

| Field | Value |
| --- | --- |
| ID | `E7g` |
| Status | `done` |
| Plan | [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [C5b](./C5b-find-in-document.md), [E7f](./E7f-font-handling-and-styling.md), [E7l](./E7l-inline-text-editor.md) |
| Dependency notes | [E7f](../done/E7f-font-handling-and-styling.md), [E7l](../done/E7l-inline-text-editor.md) (A06's report reuses A04's substitution notice and the reader's text-edit plumbing), `C5` ([web-app §C5](../../plans/web-app.md#c5-text-selection-and-search): text layer and search) |
| ADRs | Implements ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e7g-search-and-replace` |
| PR title | `feat(content): document-wide search and replace` |
| Size | M (200–600) |
| PR | [#993](https://github.com/laudebugs/laminapdf/pull/993) (op, SDK), the replace-UI PR |

## Goal

Find (B9/C5 search) and replace across pages using the E7e/E7f editing path, with preview, per-match skip, and a report of matches that could not be replaced.

## Context

- **Design (Paper):** [A06 Search and replace across the document](../../design/paper/add-edit-content.md#a06-search-and-replace-across-the-document). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [web C5](../../plans/web-app.md#c5-text-selection-and-search)

## Scope

**In scope**

- `ReplaceText { edits: Vec<{ run: TextRunRef, range, text }> }` in one transaction, with a report of skipped matches ([E7 plan](../../plans/editor/e7-editing-existing-content.md) §2.1)
- Replace UI in the find bar

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `A.08` search and replace throughout the document
- **Crates and packages:** `laminapdf-content`, `laminapdf-text`, `@laminapdf/ui`
- **`Op` variants:** `ReplaceText` (class `Content`)
- **`SaveConstraint`:** `Free` → incremental. Signed: class `Content` is a DocMDP violation at every certification level (ADR 0007 §2: P1 allows no changes; P2 allows only form filling, page templates and signing; P3 adds annotations) → blocked unless the user confirms invalidating the named signatures (ADR 0007 §3 override). With approval signatures only (no certification): `AppendOnly`, an incremental update that keeps their `/ByteRange` intact; a violation only when it changes a field locked by FieldMDP/`/Lock` (the signature panel, E10h, reports the later content change)
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `A.08` → `round-trip` (core, pdf, web, desktop)

## Tasks

- [x] Op
- [x] UI (web: a Replace row in the find bar)
- [x] Report (a count of what was replaced and what could not be)

What is left of Paper A06 (per-match checkboxes in the Results tab, the full report, the desktop app, a measured 100-page replace) is [#995](https://github.com/laudebugs/laminapdf/issues/995).

## Acceptance criteria

- [ ] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [ ] Property tests: for every new op, apply then undo leaves the overlay empty and the next save is byte-identical to the previous one (ADR 0006 §3); redo re-applies the same bytes
- [ ] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug
- [ ] Round-trip: open → op → save → reopen in lamina, pdf.js and PDFium preserves the change and everything else (page count, outline, annotations, fields, struct tree facts in `expected.json`); `qpdf --check` is clean
- [ ] Replace-all on a 100-page fixture completes within budget and undo restores it

## Post-merge checks

None.

## Tests

- Integration and e2e

## Docs to update

- User help
- [full-editor §E7](../../plans/full-editor.md#e7-editing-existing-content) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
