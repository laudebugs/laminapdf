# X14h — Run the desktop e2e specs in groups

| Field | Value |
| --- | --- |
| ID | `X14h` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14h-desktop-spec-groups` |
| PR title | `test(desktop): run the e2e specs in groups and retry a group the driver dropped` |
| Size | M (200–400) |
| PR | — |

## Goal

`apps/desktop/e2e/wdio.conf.ts` runs all 42 specs in one session, so when the WebKitGTK driver dies ("Unsupported result type") every later spec fails: 17 of 19 Linux failures ended "0 passed, 1 failed, 1 total". The other causes were the window-close test (7, #1059) and the text-box test (5 Linux, 5 Windows, 1 macOS).

## Context

- `apps/desktop/e2e/wdio.conf.ts`
- #1059
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- A few groups of specs, each its own session
- A group whose driver died runs once more, reported as flaky
- The text-box and window-close tests fixed or tracked

**Out of scope** (and which todo covers it)

- New desktop scenarios

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] A driver death fails only its group
- [ ] The report says which group ran twice

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

The desktop e2e on all three systems.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- A retry can hide a real crash; report every retry

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
