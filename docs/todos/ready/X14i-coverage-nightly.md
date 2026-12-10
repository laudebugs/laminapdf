# X14i — Measure test coverage nightly

| Field | Value |
| --- | --- |
| ID | `X14i` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14i-coverage-nightly` |
| PR title | `ci: report Rust and TypeScript coverage nightly` |
| Size | S (<200) |
| PR | — |

## Goal

Nothing measures coverage, so the audit could not rank gaps by data. A report-only nightly job would show which code no test reaches.

## Context

- `.github/workflows/nightly.yml`
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- `cargo llvm-cov` over the workspace and Vitest's coverage over the packages, uploaded as an artifact with a summary in the job summary
- Report only: no threshold fails anything

**Out of scope** (and which todo covers it)

- Coverage targets

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] The nightly's summary shows each crate's and package's line coverage

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

`workflows.rs` test for the job.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- Coverage instrumentation is slow; keep it off pull requests

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
