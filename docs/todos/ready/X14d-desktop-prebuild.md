# X14d — Build the desktop legs' shared inputs once, on Linux

| Field | Value |
| --- | --- |
| ID | `X14d` |
| Status | `ready` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | None |
| ADRs | [ADR 0018 §2](../../decisions/0018-test-strategy.md#2-ci-lanes) |
| Branch | `ci/x14d-desktop-prebuild` |
| PR title | `ci: build the desktop app's frontend packages and large fixtures once` |
| Size | M (200–400) |
| PR | — |

## Goal

Each desktop leg builds the packages the frontend imports (9.4 min on macOS, 10.8 on Windows) and may generate the large fixtures (4 min). Both are WebAssembly, JavaScript and PDF bytes, the same on every system. One Linux job could build them and hand them to the three legs as artifacts: the macOS leg would drop from about 24 to about 11 minutes, roughly 25 Mac-hours a week.

## Context

- `.github/workflows/full.yml`, the `desktop` job
- [X10b](../done/X10b-reuse-desktop-legs-that-passed.md): legs that passed are reused; the prebuild must not undo that
- The audit's numbers: [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14)

## Scope

**In scope**

- A Linux job before `desktop` that builds the frontend's packages and the fixtures and uploads them
- The legs download them, and fail if what they downloaded doesn't match the commit

**Out of scope** (and which todo covers it)

- The app's native build, which stays per system

## Tasks

- [ ] The change in scope
- [ ] ADR 0018 §2 and the CI plan updated where they describe what changed

## Acceptance criteria

- [ ] The macOS desktop leg's time falls by at least 8 minutes
- [ ] A leg that was reused (X10b) needs no prebuild

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

`workflows.rs` tests for the new job and the legs' needs.

## Docs to update

ADR 0018 §2 where it describes the jobs; the CI plan's §9.

## Risks and open questions

- An artifact built on Linux may differ from one built on macOS if a build step reads the host; check the WebAssembly is byte-identical before relying on it

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
