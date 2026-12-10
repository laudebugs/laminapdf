# X13 — CI quick wins from the December audit

| Field | Value |
| --- | --- |
| ID | `X13` |
| Status | `done` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/quick-wins` |
| PR title | `ci: quick wins from the December audit, and todos for the rest` |
| Size | S (<200) |
| PR | [#1086](https://github.com/laudebugs/laminapdf/pull/1086) |

## Goal

The December audit (plan §9) found jobs that add no signal, a Mac leg mostly cancelled, `main` rarely checked to the end, and a cache rebuilt on most engine changes. This todo makes the changes that need no new code, and files the rest as X14a–X14i.

## Context

- [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14): the audit's numbers
- [X9a](X9a-macos-x64-rust-off-prs.md) and [X9d](X9d-cancel-superseded-main-runs.md), which this changes

## Scope

**In scope**

- `Check (Linux ARM64)` removed: `Rust (linux-arm64)`, `TypeScript` and the `changes` job's docs checks cover it
- `Check (Windows x64)` runs `check docs` and `check ts`; the Windows Rust legs run `check rust`
- macOS x64 Rust off pushes to `main`; the nightly's `rust-macos-x64` runs it
- `cancel-in-progress` only on pull requests
- The desktop fixtures cache keyed on its generator and a version

**Out of scope** (and which todo covers it)

- Everything in X14a–X14i

## Tasks

- [x] The workflow changes and the `workflows.rs` tests that pin them
- [x] ADR 0018 amended; the plan's §9; todos X14a–X14i

## Acceptance criteria

- [x] `cargo test -p xtask workflows` passes
- [ ] A week of `main` runs finishes most pushes (post-merge)

## Post-merge checks

A week after merging, count the pushes to `main` whose runs finished, against 11 of 59 before.

## Tests

The `workflows.rs` tests for the Rust legs and the concurrency setting.

## Docs to update

ADR 0018 §2; CI caching plan §9.

## Risks and open questions

- A failure on `main` is attributed to a batch of commits, not one
- A macOS x64-only break shows the night after it merges

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
