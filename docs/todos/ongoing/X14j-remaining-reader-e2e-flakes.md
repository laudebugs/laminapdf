# X14j — Fix the reader e2e flakes X14a left

| Field | Value |
| --- | --- |
| ID | `X14j` |
| Status | `ongoing` |
| Plan | [CI caching §9](../../plans/ci-caching.md#9-the-december-audit-x13x14) |
| Round / milestone | Round X (cross-cutting): CI |
| Depends on | [X14a](../done/X14a-flaky-reader-e2e.md) |
| ADRs | [ADR 0018 §4](../../decisions/0018-test-strategy.md#4-flaky-tests) |
| Branch | `ci/x14j-remaining-reader-e2e-flakes` |
| PR title | `test(web): fix the reader e2e flakes X14a left` |
| Size | M (200–400) |
| PR | [#1105](https://github.com/laudebugs/laminapdf/pull/1105) |

## Goal

[X14a](../done/X14a-flaky-reader-e2e.md) made the suite's waits deterministic and fixed the flakes it could reproduce locally. These are the ones it couldn't reproduce or didn't reach. Each needs its cause found, in the test or in the app, until it passes 20 runs in a row in the browser it fails in.

## Context

The failures, from CI between 2026-12-04 and 12-10 (on `main` and on pull requests whose code matched it), plus one found locally:

- `forms-behaviour`, WebKit: "saves without a refused answer…" and "asks before a save drops a refused answer…" wait for `.lamina-form-note-problem` after `enter(page, "due", …)`, and it never shows
- `sanitise`, WebKit: "sanitises hidden-everything.pdf…" fails and passes on its retry
- `organise-documents`, Firefox: "asks for the permissions password before extracting pages…" fails and passes on its retry
- `forms-design`, Firefox: "draws a field of every type…" (keys and handles) and WebKit "ends a drag that loses the window…"
- `existing-content`, Firefox: resize and restack ([#1076](https://github.com/laudebugs/laminapdf/issues/1076))
- `form-data`, WebKit and Firefox: "leaves the fields a signature locks as they are on reset…"
- `comment`, WebKit: the mouse test's polyline ([#1095](https://github.com/laudebugs/laminapdf/issues/1095))
- WebKit: a press on a menu item while the menu is still entering can be lost ([#1090](https://github.com/laudebugs/laminapdf/issues/1090)); `touch-annotating` waits for the menu to rest

`edit-mode-costs` is [X14c](../ready/X14c-trim-slow-e2e.md)'s: it moves to Chromium only.

## Scope

**In scope**

- Each test above: its cause found and fixed; an app bug gets its own commit and test
- The rest of #1090, in the app if a person can hit it

**Out of scope** (and which todo covers it)

- Running e2e files in parallel ([X14f](../ready/X14f-parallel-e2e-files.md))

## Tasks

- [ ] The change in scope
- [ ] The CI plan's §9 updated

## Acceptance criteria

- [ ] Each test above passes 20 runs in a row in its failing browser (`--retry=0`)

## Post-merge checks

A week of runs on `main` compared with the audit's numbers in the plan.

## Tests

Each fixed test run 20 times in its failing browser before pushing.

## Docs to update

The CI plan's §9.

## Risks and open questions

- Fixing a test can hide an app race; when the race is the app's, fix the app

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
