# E12j — Apply dialog and verification report

| Field | Value |
| --- | --- |
| ID | `E12j` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12b](../done/E12b-mark-and-review.md), [E12o](./E12o-ungate-and-sdk.md) |
| ADRs | Follows [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0010](../../decisions/0010-platform-adapter.md) |
| Branch | `feat/e12j-apply-dialog-and-report` |
| PR title | `feat(ui): apply redactions and show the verification report` |
| Size | L (400–800) |
| PR | — |

## Goal

The interface for applying: the confirm dialog (accepted marks, marks left as they are, the derived terms to confirm and edit, unmarked copies of the same text with **Mark them too**, other layers, the full rewrite, the signatures that will be removed), the docked verification report, the render check the edge runs with the overlay left out, the blocked Save with its reason and fixes, acknowledgements, **Check again**, **Export report…** and **Copy as text**. G.06 flips to `round-trip` for web and desktop.

## Context

- **Design (Paper):** [G10 Apply redactions and verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E12 feature plan §4](../../plans/editor/e12-redaction.md#4-scrubbing-every-other-layer-e12d-e12l) (the terms), [§5](../../plans/editor/e12-redaction.md#5-the-verification-report-and-the-leak-gate-e12i-e12j), [§6](../../plans/editor/e12-redaction.md#6-saving-and-the-save-constraint) and [§8](../../plans/editor/e12-redaction.md#8-differences-between-the-shells)
- [UI/UX plan §5.7](../../plans/ui-ux.md#57-trust-surfaces-r9r13): saving is blocked while the report shows a leak

## Scope

**In scope**

- The confirm `alertdialog` with the terms list (whole stretches ticked, single words offered unticked; each editable or removable; short terms marked "matched as exact values only"), unmarked copies and **Mark them too**
- The report panel, the danger strip, the blocked Save (`aria-disabled`, `aria-describedby`), acknowledgements of warning rows
- The render check: the worker's (web) or the engine's (desktop) renderer draws each changed page with the overlay stream left out, and each area must show only the page background or a blanked image's fill; a failure is a leak
- Fix actions (**Remove attachment** through `DeleteAttachment`, **Mark them too**) and automatic re-checks
- Export report (JSON) and Copy as text, both with terms as ordinals and counts only
- The G10 claim reworded to "The text under your marks, and the copies listed here, can't be found in the file", recorded as a deviation in the area document
- The large-file suggestion on the web (`Limits`); the recovery copy dropped once the redacted file is saved
- e2e on web and desktop

**Out of scope** (and which todo covers it)

- Find sensitive content: [E12e](E12e-sensitive-search.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction
- **Crates and packages:** `@laminapdf/ui`, `apps/web`, `apps/desktop`
- **`Op` variants:** none new (applies `ApplyRedactions`, fixes with existing ops)
- **`SaveConstraint`:** as E12n; the dialog names the signatures from `would_invalidate()`
- **Web vs desktop:** identical apart from the large-file suggestion (plan §8)
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `G.06` → `round-trip` for web and desktop

## Tasks

- [ ] Confirm dialog and terms list
- [ ] Report panel and render check
- [ ] Blocked Save, fixes, acknowledgements
- [ ] Export and Copy as text
- [ ] Recovery copy
- [ ] e2e
- [ ] Desktop Redact mode, the marking half E12b left for the desktop, with its WebdriverIO e2e ([#970](https://github.com/laudebugs/laminapdf/issues/970))
- [ ] Redact mode's open gaps from E12b ([#972](https://github.com/laudebugs/laminapdf/issues/972))

## Acceptance criteria

- [ ] Playwright and WebdriverIO: mark, accept, confirm the terms, apply, see every row pass, save, reopen, the text is gone; with a leaking attachment, Save stays disabled until **Remove attachment**
- [ ] The render check fails on a fixture whose glyphs were left under the overlay on purpose (a test double of the removal), proving it doesn't pass because of the overlay
- [ ] The signed-file path names each signature and saves only after confirmation
- [ ] The exported report and the Copy as text output hold no fixture secret marker, no hash of one and no term length
- [ ] After saving, the recovery copy holds nothing of the unredacted document
- [ ] axe finds nothing on the dialog and the panel

## Post-merge checks

None.

## Tests

- Vitest for the dialog, the terms list, the panel, the blocked Save and Copy as text; e2e as above

## Docs to update

- User help: applying redactions and reading the report
- `docs/design/paper/sign-protect-redact.md` G10: the reworded claim, as a deviation
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- Gallery screenshots can't be refreshed here (the gallery update times out in Docker); say so in the PR

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
