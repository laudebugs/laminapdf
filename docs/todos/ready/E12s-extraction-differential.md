# E12s — The extraction differential and the text-fixture goldens

| Field | Value |
| --- | --- |
| ID | `E12s` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](../done/E12c-apply-content-removal.md), [E12r](../done/E12r-redact-fuzz.md) |
| ADRs | Follows [0018](../../decisions/0018-test-strategy.md), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) |
| Branch | `test/e12s-extraction-differential` |
| PR title | `test(redact): extraction differential and text-fixture goldens` |
| Size | M (200–400) |
| PR | — |

## Goal

The pdf.js and PDFium extraction differential for applied redactions, and what E12c left of its fixtures: the two missing fixtures and the golden outputs of the text fixtures. Split from E12r, which shipped the fuzz target.

## Context

- [E12 feature plan §11](../../plans/editor/e12-redaction.md#11-tests) (the `ApplyRedactions` row)
- E12c's `crates/laminapdf-ops/tests/redaction_apply.rs`, whose corpus sweep stands in until then

## Scope

**In scope**

- The pdf.js and PDFium extraction differential over the applied redaction fixtures, sampled in the full lane's `live-differentials` job with its exceptions file (a mode in `tools/xtask/src/live/mode.rs`, `tools/differential/`, `changes/differential.rs` and the `differential-<mode>` flag)
- Seeds with forms for the oracle that the fuzz target does not have yet: `fixtures/redaction/form-shared.pdf`, `form-nested.pdf`, `resources-shared.pdf` and `contents-shared.pdf` are seeds already; add files with a form in a form, a form drawing a shading or a pattern, and forms that fan out, and make the `redact` oracle also check that no original applying replaced is reachable from the trailer
- A malformed form a lenient reader repairs (a stream dictionary with a stray `>>`, review round 2's `p11`): applying must refuse it or copy what readers draw, never draw something else
- `fixtures/redaction/text-ocr.pdf` (a scan with aligned invisible text) and `text-area-mark.pdf` (an area drawn round a name), with apply tests
- Golden outputs of the text fixtures after applying, and secret markers in the `.expected.json` of the width pairs (`width-*`, `text-justified-*`, `text-split-bt-*`, `text-td-words-*`, `text-centred-*`, `text-right-*`, `text-rtl-*`, `text-rtl-justified`, `text-columns`), which list none now

**Out of scope** (and which todo covers it)

- The four-extractor leak suite: [E12f](E12f-leak-tests.md)

## Tasks

- [ ] Differential with exceptions
- [ ] The two fixtures and the form shapes, with apply tests
- [ ] Goldens and secret markers

## Acceptance criteria

- [ ] The differential runs with `--sample` locally and in the full lane
- [ ] Each new fixture has an apply test, and its `.expected.json` lists its secret markers

## Post-merge checks

- The first full-lane run of the differential is green

## Tests

- The differential; the apply tests

## Docs to update

- `docs/agents/commands.md`: the differential

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
