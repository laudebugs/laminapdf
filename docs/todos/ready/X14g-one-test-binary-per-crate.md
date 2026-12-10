# X14g — Build one integration test binary per crate

| Field | Value |
| --- | --- |
| ID | `X14g` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14g-one-test-binary-per-crate` |
| PR title | `test: one integration test binary per crate` |
| Size | L (400–800) |
| PR | — |

## Goal

nextest builds 380 binaries from 340 `tests/*.rs` files (62 in `laminapdf-save`, 55 in `laminapdf`, 52 in `laminapdf-ops`). Linking them takes 4.6 minutes on Linux, 7.8 on macOS and 12.1 on Windows, while running the 7,920 tests takes 2.5 to 5. One binary per crate (`tests/it/main.rs` with a module per file) would save an estimated 3 to 8 minutes per Rust leg.

## Context

- The `tests/` folders of the crates above
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- Each crate's integration tests in one binary, one module per old file
- Test names stay findable: the module is the old file's name

**Out of scope** (and which todo covers it)

- Unit tests inside `src/`

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] The test build is at least 3 minutes shorter on macOS
- [ ] The test count is unchanged

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

The whole workspace's tests, before and after, with the same count.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- A test that relied on running in its own process (globals, environment) breaks; nextest still runs each test in its own process, so few should

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
