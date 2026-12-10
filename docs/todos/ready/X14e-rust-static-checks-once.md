# X14e — Run the Rust checks that don't depend on the host once

| Field | Value |
| --- | --- |
| ID | `X14e` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14e-rust-static-checks-once` |
| PR title | `ci: run Rust's host-independent checks once, on Linux` |
| Size | M (200–400) |
| PR | — |

## Goal

Every Rust leg runs fmt, maintainability, the lockfile check, the wasm32, iOS and Android checks, six wasm32 clippy passes, rustdoc and cargo-deny: about 7 of 24 minutes on macOS. They give the same answer on every host, and 14 of the 19 failures of `Rust (linux-x64)` in the audit's week were these checks, repeated on every leg. The Arm64 legs also never failed when `linux-x64` passed, over 179 complete matrices.

## Context

- `check_rust` in `tools/xtask/src/main.rs`
- `.github/workflows/ci.yml`, the `rust` job
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- A fast Linux job runs the host-independent checks; each Rust leg runs host clippy and the tests
- `Rust (linux-arm64)` and `Rust (windows-arm64)` move to pushes to `main`; one Windows leg stays on pull requests

**Out of scope** (and which todo covers it)

- The render goldens on macOS Arm64, which stay

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] Each Rust leg is at least 5 minutes shorter on macOS
- [ ] `cargo xtask check rust` still runs everything locally

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

`workflows.rs` tests for the split.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- An Arm64-only break lands on `main` before anyone sees it

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
