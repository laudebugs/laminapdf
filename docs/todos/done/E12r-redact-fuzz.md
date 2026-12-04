# E12r — The redact fuzz target

| Field | Value |
| --- | --- |
| ID | `E12r` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](./E12c-apply-content-removal.md) |
| ADRs | Follows [0018](../../decisions/0018-test-strategy.md), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) |
| Branch | `feat/e12r-redact-fuzz` |
| PR title | `test(redact): fuzz target` |
| Size | M (200–400) |
| PR | — |

## Goal

A `redact` fuzz target (marks from the input's own bytes on every fuzz seed, built with `--cfg laminapdf_unstable_redaction` in the nightly lane; its oracle: what the marks selected is on the page fewer times after applying) with its `fixtures/regressions/redact` folder on `laminapdf-model`'s guard list. The extraction differential and the fixtures E12c left are [E12s](../ready/E12s-extraction-differential.md).

## Context

- [E12 feature plan §11](../../plans/editor/e12-redaction.md#11-tests) (the `ApplyRedactions` row)
- E12c's `crates/laminapdf-ops/tests/redaction_apply.rs`, whose corpus sweep stands in until then

## Scope

**In scope**

- `fuzz/fuzz_targets/redact.rs`, its entry shared with a replay test (`crates/laminapdf-ops/tests/redact_regressions.rs`), its nightly matrix entry, the `cfg` in every `cargo xtask fuzz` build and run, the regressions folder
- Seeds: the redaction, corpus, golden and content PDFs

**Out of scope** (and which todo covers it)

- The extraction differential, the form shapes, the missing fixtures and the goldens: [E12s](../ready/E12s-extraction-differential.md)
- The four-extractor leak suite: [E12f](../ready/E12f-leak-tests.md)

## Tasks

- [x] Fuzz target and nightly step

## Acceptance criteria

- [x] The target runs in the nightly lane with the `cfg`; a found crash lands in `fixtures/regressions/redact` and is replayed (a 420 s local run: 52,654 inputs, no crash)

## Post-merge checks

- The first nightly run of the target is green

## Tests

- The fuzz target; the replay test

## Docs to update

- `docs/agents/commands.md`: the target

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
