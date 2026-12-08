# E19a — Edit mode's speed, measured and gated

| Field | Value |
| --- | --- |
| ID | `E19a` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E6f](./E6f-reload-budget.md), [E7k](./E7k-select-transform-ui.md), [E7l](./E7l-inline-text-editor.md) |
| ADRs | Follows [0018](../../decisions/0018-test-strategy.md) (tier 11: a gate compares with a recorded baseline, never an absolute duration) |
| Branch | `perf/e19a-edit-mode-measurements` |
| PR title | `perf(viewer): measure Edit mode's drags, edits and follow-up reads` |
| Size | M (200–400) |
| PR | [#1038](https://github.com/laudebugs/laminapdf/pull/1038) |

## Goal

Edit mode feels slow on the web and the desktop, and no figure says where. The two edit figures today time the bare viewer with Edit mode off: E1g's turn of a page (up to twenty in a row) and E6f's one placed picture on a freshly opened file. This PR adds the figures a person feels in Edit mode to the viewer's performance harness, records the web's baselines, and so gives every later todo of the round a number to move.

## Context

- [Full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): the audit's four causes of lag, which these figures must tell apart
- [E6 plan §6a](../../plans/editor/e6-adding-content.md#6a-reload-after-a-content-edit-measured-and-gated): how the reload is measured and gated now, and why a laptop's figure is never a baseline
- `packages/viewer/perf/` (`scenarios.ts`, `reload.ts`, `gate.ts`, `reload.json`): the harness this extends
- [ADR 0018](../../decisions/0018-test-strategy.md) tier 11: no gate on an absolute duration

## Scope

**In scope**

- Harness scenarios that run the built reader (`apps/web`) with Edit mode on, not the bare viewer: the harness serves the reader's production build as it serves its demo page, so `@laminapdf/viewer` gains no dependency on the app
- The figures below, per browser, in the report and the nightly history
- The web's reload baselines in `reload.json`, recorded from CI runs, which turns the existing web gate on

**Out of scope** (and which todo covers it)

- Any fix: E19b, E19c, E19d and E19e
- A desktop interaction harness in the webview: the desktop's engine figures stay in `cargo xtask desktop-reload`; this PR adds only the twentieth-edit and placed-picture cases to that bench

**Editor facts**

- **Crates and packages:** `@laminapdf/viewer` (perf harness), `apps/web`, `laminapdf-desktop-engine` (bench)
- **`SaveConstraint`:** none; nothing is saved
- **Web vs desktop:** the web is measured in the browser; the desktop's engine in its bench
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [x] A scenario that enters Edit mode on the 100-page fixture and drags an added shape across the page with real pointer events: the median and the 95th percentile frame time, and the count of long tasks over 50 ms
- [x] The same drag for an object the file already had, and for a hover sweep across a page with the Edit text tool on
- [x] The time from an edit to sharp pixels with Edit mode on: from the pointer's release to `whenDrawn`, so the follow-up reads are in the figure. Taken from outside the reader, with no hook in it: from the release to the last render's answer (drawn) and to the last read's answer (settled)
- [x] The same figure for the twentieth edit in a row, and for the edit after a 2 MB picture was placed
- [x] The same figure after 50 pages were scrolled through in Edit mode
- [x] The count of worker calls one edit causes, by method, read from the client: a figure that needs no clock and so can be asserted
- [x] The count of React commits of the reader's root one edit causes (React's profiler in a perf build): asserted too
- [x] `perf/run.ts`: `--only edit-mode`; `perf/serve.ts`: serve `apps/web/dist` (built by `cargo xtask web build` before the run)
- [x] `benches/reload.rs`: the twentieth edit and the edit after a placed picture
- [x] Record the web's reload baselines in `reload.json` from three CI runs; add the new timed figures to the history as report-only until they have baselines, then record those too, so the twentieth edit and the placed picture are gated like the first edit. Done: the baselines come from four release gates on one CPU (a fifth ran on a slower CPU, so the reload is gated on that CPU only); the timed figures are in the history, frame times aside. Waiting: their baselines need a nightly that records them on CI ([#1043](https://github.com/laudebugs/laminapdf/issues/1043))

## Acceptance criteria

- [x] `pnpm --filter @laminapdf/viewer perf --only edit-mode` prints every figure above for Chromium, and the nightly records them for Chromium, Firefox and WebKit (`cargo xtask nightly` does; a hosted nightly is [#1043](https://github.com/laudebugs/laminapdf/issues/1043))
- [x] The two counted figures (worker calls and root commits per edit) are asserted in a test that runs in the PR lane, at the values main has today, with a comment naming the todo that lowers each
- [x] `reload.json` holds the web's baselines and `cargo xtask viewer-perf --gate` gates them
- [x] The E19 section of the plan records the figures measured on main, per cause

## Post-merge checks

- [ ] The first nightly after merge records the new figures in the history ([#1043](https://github.com/laudebugs/laminapdf/issues/1043): no hosted nightly runs the harness yet)

## Tests

- `perf/report.test.ts` and `perf/gate.test.ts`: the new figures' keys and gates
- The counted figures' test in `apps/web/e2e/`

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): the measured figures; tick the to-do
- `docs/agents/commands.md`: the `--only edit-mode` scenario
- `docs/agents/layout.md`: the new harness files

## Risks and open questions

- **Frame times vary between runners.** They are report-only until the nightly's history shows their spread; the counted figures carry the PR gate meanwhile.
- **A real pointer drag in WebKit under Playwright** may coalesce moves differently from Safari. Report the event count beside the frame time so a change in it shows.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
