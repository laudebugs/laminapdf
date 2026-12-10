# X14c — Trim the slowest e2e tests

| Field | Value |
| --- | --- |
| ID | `X14c` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14c-trim-slow-e2e` |
| PR title | `test: run cost checks in one browser and test the step limit below e2e` |
| Size | S (<200) |
| PR | — |

## Goal

A few tests take minutes in every browser to check something that doesn't depend on the browser. `edit-mode-costs` takes about 108 s in each of three browsers and counts JavaScript calls; `edit-session`'s 500-step test takes 145 s through the palette; a sanitise test over 400,000 elements hit nextest's 120 s limit on macOS x64.

## Context

- `apps/web/e2e/edit-mode-costs.e2e.test.ts`
- `apps/web/e2e/edit-session.e2e.test.ts`, the 500-step test (Chromium only already)
- `sanitise_review::…four_hundred_thousand_elements…` in `crates/`
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- `edit-mode-costs` runs in Chromium only, as `edit-session`'s long test does
- The step limit is unit-tested where it is enforced; the e2e drives it with a small injected limit
- The 400,000-element test joins the `#[ignore]` scaling tests the nightly runs

**Out of scope** (and which todo covers it)

- Other tests' speed

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] Each browser leg is at least two minutes shorter, from a run's timings
- [ ] The step limit and the large sanitise case are still tested

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

The new unit test for the step limit; the moved test still runs in the nightly.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- None worth noting

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
