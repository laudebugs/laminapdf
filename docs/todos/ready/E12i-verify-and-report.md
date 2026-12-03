# E12i — Verify redactions and keep the report

| Field | Value |
| --- | --- |
| ID | `E12i` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12d](./E12d-scrub-annotations-fields-actions.md), [E12h](./E12h-paths-shadings-patterns.md), [E12k](./E12k-image-pixels.md), [E12l](./E12l-scrub-metadata-attachments.md), [E12m](./E12m-fonts-and-tags.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0026](../../decisions/0026-error-and-diagnostic-contract.md) |
| Branch | `feat/e12i-verify-and-report` |
| PR title | `feat(redact): verify redactions and keep the report in the document` |
| Size | L (400–800) |
| PR | — |

## Goal

`ApplyRedactions`, still behind the `cfg`, checks its own result: `verify_redactions` runs every row of the plan's report, a hard failure rolls the op back with `redaction-incomplete`, and the report it writes lives in the overlay with the generation it was computed at, so undo clears it and any later op makes it stale.

## Context

- [E12 feature plan §5](../../plans/editor/e12-redaction.md#5-the-verification-report-and-the-leak-gate-e12i-e12j): the rows, hard failures, leaks, warnings, the report's rules
- E11d's in-op scan (`sanitise-incomplete`) is the model for `redaction-incomplete`

## Scope

**In scope**

- `verify_redactions(doc, &AppliedRedactions) -> RedactionReport`, a pure read that returns a fresh report and stores nothing; run inside the op and on demand ("Check again")
- Every row of plan §5, "Unmarked copies" and "Terms not searched" included; the page-text row reads every reachable content-like stream (forms drawn or not, `/Stm` references, soft-mask groups, patterns, Type 3 procedures, appearances)
- The report in the overlay with its generation; undo of the apply clears it; any later op marks it stale
- The report's JSON (`laminapdf.redaction/1`): terms as ordinals with counts, never text, hashes or lengths
- `redaction-incomplete` and `redaction-mark-missing`: entries in `fixtures/codes.json` and `docs/errors/` pages

**Out of scope** (and which todo covers it)

- The save: recomputing a stale report, the byte scan, `redaction-leak`, the rewrite, `/ID[0]`: [E12n](E12n-save-scan-and-rewrite.md)
- Ungating and the SDK: [E12o](E12o-ungate-and-sdk.md)
- The report panel and the render check: [E12j](E12j-apply-dialog-and-report.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] `verify_redactions` and the rows
- [ ] The report in the overlay
- [ ] The JSON schema
- [ ] Error codes
- [ ] From E12c: report that another tool's `/RO` on an applied mark was ignored (E12c never draws it, but has no report to say so)

## Acceptance criteria

- [ ] A deliberately broken scrubber makes the op fail with `redaction-incomplete`, and nothing changes
- [ ] Each row passes on its plan §10 fixture and fails on a fixture built to break it
- [ ] Undo of the apply clears the report; a fix op marks it stale; `verify_redactions` changes nothing in the document
- [ ] The report JSON holds no fixture secret marker, no hash of one and no term length

## Post-merge checks

None.

## Tests

- Unit per row; golden `RedactionReport` JSON per fixture
- The `redact` fuzz target's oracle becomes the full `verify_redactions` plus a marker scan

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §5
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- The page-text row walks every content-like stream; it shares E11d's work budget, and running out fails the op (fail closed)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
