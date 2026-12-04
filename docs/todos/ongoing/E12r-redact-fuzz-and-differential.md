# E12r — The redact fuzz target and the extraction differential

| Field | Value |
| --- | --- |
| ID | `E12r` |
| Status | `ongoing` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](../done/E12c-apply-content-removal.md) |
| ADRs | Follows [0018](../../decisions/0018-test-strategy.md), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) |
| Branch | `test/e12r-redact-fuzz-and-differential` |
| PR title | `test(redact): fuzz target and extraction differential` |
| Size | M (200–400) |
| PR | — |

## Goal

The two test tiers E12c's todo listed and left: a `redact` fuzz target (random marks on every fuzz seed, built with `--cfg laminapdf_unstable_redaction` in the nightly lane; its oracle a token scan for removed codes, then E12i's `verify_redactions` once it lands) with its `fixtures/regressions/redact` folder on `laminapdf-model`'s guard list, and a differential in which pdf.js and PDFium extract the same text as Lamina PDF outside the marks on the E12c fixtures.

## Context

- [E12 feature plan §11](../../plans/editor/e12-redaction.md#11-tests) (the `ApplyRedactions` row)
- E12c's `crates/laminapdf-ops/tests/redaction_apply.rs`, whose corpus sweep stands in until then

## Scope

**In scope**

- `fuzz/fuzz_targets/redact.rs`, its nightly step with the `cfg`, the regressions folder
- Seeds with forms (E12g): `fixtures/redaction/form-shared.pdf`, `form-nested.pdf`, `resources-shared.pdf` and `contents-shared.pdf`, and files with a form in a form, a form drawing a shading or a pattern, and forms that fan out; the oracle also checks that no original applying replaced is reachable from the trailer
- A malformed form a lenient reader repairs (a stream dictionary with a stray `>>`, review round 2's `p11`): applying must refuse it or copy what readers draw, never draw something else
- The pdf.js and PDFium extraction differential, sampled in the full lane's `live-differentials` job with its exceptions file

**Out of scope** (and which todo covers it)

- The four-extractor leak suite: [E12f](E12f-leak-tests.md)

## Tasks

- [ ] Fuzz target and nightly step
- [ ] Differential with exceptions
- [ ] From E12c: `fixtures/redaction/text-ocr.pdf` (a scan with aligned invisible text) and `text-area-mark.pdf` (an area drawn round a name), with apply tests
- [ ] From E12c: golden outputs of the text fixtures after applying, and secret markers in the `.expected.json` of the width pairs (`width-*`, `text-justified-*`, `text-split-bt-*`, `text-td-words-*`, `text-centred-*`, `text-right-*`, `text-rtl-*`, `text-rtl-justified`, `text-columns`), which list none now

## Acceptance criteria

- [ ] The target runs in the nightly lane with the `cfg`; a found crash lands in `fixtures/regressions/redact` and is replayed
- [ ] The differential runs with `--sample` locally and in the full lane

## Post-merge checks

- The first nightly run of the target is green

## Tests

- The fuzz target; the differential

## Docs to update

- `docs/agents/commands.md`: the target and the differential

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
