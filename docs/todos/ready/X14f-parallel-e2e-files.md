# X14f — Run the reader e2e files in parallel

| Field | Value |
| --- | --- |
| ID | `X14f` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | [X14a](../ongoing/X14a-flaky-reader-e2e.md) |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14f-parallel-e2e-files` |
| PR title | `test(web): run the reader's e2e files two at a time` |
| Size | S (<200) |
| PR | — |

## Goal

`apps/web/vitest.e2e.config.ts` sets `fileParallelism: false`, so the 444 tests run one file at a time: 19.8 minutes in Chromium and 30.8 in WebKit, about 85% of each browser leg. Each file launches its own browser already. Two workers would take about 12 minutes off the WebKit leg.

## Context

- `apps/web/vitest.e2e.config.ts`
- The e2e server's setup, which every file shares
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- Two (or more, if the runner holds) files at a time, with whatever the shared server needs

**Out of scope** (and which todo covers it)

- Fixing flaky tests ([X14a](../ongoing/X14a-flaky-reader-e2e.md), which goes first)

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] The WebKit leg is at least 8 minutes shorter
- [ ] Its flake rate over a week is no worse than before

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

The suite itself, run five times in each browser before merging.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- More timing flakes under load

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
