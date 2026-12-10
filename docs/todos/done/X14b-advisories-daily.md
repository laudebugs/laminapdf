# X14b — Check security advisories daily, not on every pull request

| Field | Value |
| --- | --- |
| ID | `X14b` |
| Status | `done` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14b-advisories-daily` |
| PR title | `ci: check crate advisories in a daily job that opens an issue` |
| Size | S (<200) |
| PR | [#1088](https://github.com/laudebugs/laminapdf/pull/1088) |

## Goal

`cargo xtask check rust` runs `cargo deny check`, which includes advisories. A newly yanked or vulnerable crate then fails every open pull request and `main` at once, whatever they changed: `ecdsa` 0.17.0 did so on 2026-12-09, and five of the 19 failures of `Rust (linux-x64)` in the audit's week were advisories. This todo keeps bans, licences and sources on pull requests and moves advisories to a daily job that opens an issue.

## Context

- `cargo_deny` in `tools/xtask/src/main.rs`
- `.github/workflows/nightly.yml`: how a job's failure opens or updates the `nightly` issue
- `deny.toml`
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- Pull requests run `cargo deny check bans licenses sources`, for both workspaces
- A daily job runs `cargo deny check advisories` and opens or updates an issue when it fails
- `cargo xtask deny` keeps running all four, for a person checking before a release

**Out of scope** (and which todo covers it)

- The release lane, which keeps all four checks

## Tasks

- [x] The change in scope
- [x] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [x] A pull request's Rust job passes with a yanked crate in the lockfile
- [x] The daily job opens an issue for it, and the release lane still refuses it

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

`workflows.rs` tests for the new job and for the PR checks' arguments.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- A vulnerable crate can now merge for up to a day; the release lane still refuses to publish it

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
