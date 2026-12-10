# X14a — Fix the reader e2e tests that fail by design

| Field | Value |
| --- | --- |
| ID | `X14a` |
| Status | `done` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14a-flaky-reader-e2e` |
| PR title | `test(web): fix the flaky reader e2e tests` |
| Size | M (200–400) |
| PR | [#1089](https://github.com/laudebugs/laminapdf/pull/1089) |

## Goal

In the week of 2026-12-03, WebKit failed 47 of 147 browser runs and Firefox and Chromium failed on `main` code that had already passed its PR. About ten tests account for most of it, and only #1076 and #1077 have issues. This todo makes those tests deterministic, so a red browser job means a bug again.

## Context

- `apps/web/e2e/touch-annotating.e2e.test.ts` lines 251–275: four `waitForTimeout(1500)`
- `apps/web/e2e/protect.e2e.test.ts` lines 446, 480, 516: fixed 300–800 ms sleeps
- The 148 `waitForEvent` call sites; #1077 is one left pending after its test
- The failing tests, by count: `comment` marks (9 WebKit), `comments-panel` Next/Previous (3 in each browser: probably a real race), `touch-annotating` (3 WebKit, 4 Firefox), `sanitise` hidden-everything (6 WebKit), `forms-behaviour` refused answer (5 WebKit), `forms-design` keys and handles (6 Firefox), `existing-content` resize and restack (6 Firefox; #1076), `protect` permissions password (4 Chromium), `edit-mode-costs` (3 WebKit)
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- Replace every fixed sleep in the reader e2e suite with a poll on what the test waits for
- One helper that starts a `waitForEvent` and always settles it, used at every call site (#1077)
- Find and fix each test above, or the race in the app it exposes; an app bug gets its own commit and test
- Issues for any left unfixed, labelled as the nightly labels flakes

**Out of scope** (and which todo covers it)

- Running e2e files in parallel ([X14f](../ready/X14f-parallel-e2e-files.md))
- The flakes this todo couldn't reproduce locally or didn't reach, listed in [X14j](../ongoing/X14j-remaining-reader-e2e-flakes.md) (moved there on 2026-12-10)

## Tasks

- [x] The change in scope
- [x] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [x] No `waitForTimeout` left in `apps/web/e2e`, or each one left says why it can't be a poll
- [x] Each test this todo fixed passes 20 runs in a row in its failing browser (the rest moved to [X14j](../ongoing/X14j-remaining-reader-e2e-flakes.md))
- [x] The `waitForEvent` helper is the only way the suite waits for an event

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

Each fixed test run 20 times in its failing browser (`--repeat` or a loop) before pushing.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- Fixing a test can hide an app race; when the race is the app's, fix the app

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
