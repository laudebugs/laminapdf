# E12o — Make ApplyRedactions public

| Field | Value |
| --- | --- |
| ID | `E12o` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12n](./E12n-save-scan-and-rewrite.md), [E12p](../done/E12p-glyph-ink-boxes.md), [E12r](../done/E12r-redact-fuzz.md), [E12t](../ongoing/E12t-ink-boxes-std14-and-cff.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12o-ungate-and-sdk` |
| PR title | `feat(redact): public ApplyRedactions in the library and the SDK` |
| Size | M (200–400) |
| PR | — |

## Goal

With removal, scrubbing, the check and the save complete, remove the `laminapdf_unstable_redaction` cfg: `ApplyRedactions` joins the default `Op` enum, `laminapdf`, `@laminapdf/sdk` and the JSON schema, with docs, an example and a frozen sample. G.06 flips to `round-trip` for core and `pdf`.

## Context

- [E12 feature plan §2](../../plans/editor/e12-redaction.md#2-the-operations) and [§7](../../plans/editor/e12-redaction.md#7-crate-and-package-changes) (the gate and why it is a `cfg`)

## Scope

**In scope**

- Remove the `cfg` from `laminapdf-ops` and `laminapdf-content`, its `unexpected_cfgs` entry and the CI step
- `ApplyRedactions`, `redaction_marks`, `redaction_selection` and `verify_redactions` in `laminapdf` and `@laminapdf/sdk`; tsify types; the first `fixtures/ops/v1/` sample
- The library guide's redaction page and a runnable example

**Out of scope** (and which todo covers it)

- The apply dialog and the report UI: [E12j](E12j-apply-dialog-and-report.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction
- **Crates and packages:** `laminapdf-ops`, `laminapdf-content`, `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk`, CI
- **`Op` variants:** `ApplyRedactions` (public)
- **`SaveConstraint`:** as E12n
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `G.06` → `round-trip` for core and `pdf`; web and desktop flip in [E12j](E12j-apply-dialog-and-report.md)

## Tasks

- [ ] Before removing the gate, close E12c's open leaks and false refusals (E12 plan §3.2, "As built"):
  - a column placed by a line move or a text matrix whose numbers came from the removed text (words placed one by one with `Td` from a name's start, a text object at the name's end plus a gap)
  - a lone centred or right-aligned line, and a line whose end falls within half a point of a neighbour's by chance, keeping an edge the width set (and, since E12g, a lone line placed by a `cm` or a form's matrix set from its width keeping that transformation)
  - false refusals: annotations on the text after a removed stretch (move their rectangles with the text or delete them first), right-to-left marks positioned one by one, and a size-aware pad for the off-line glyph check
- [ ] Before removing the gate, close E12g's open items (E12 plan §3.3, "As built"):
  - a copied form's kept clip whose edge lies more than 2 em past the line's end keeps its place, which the form's producer may have set from the text's width (measured: edges 40 and 150 points past the line give the width pair different content)
  - an original a page still draws somewhere no one sees it (a second `Do` placed off the page, under an opaque box or clipped away) stays in the file; the draw graph counts every drawing of a page, wherever it lands
  - an annotation meeting an applied mark loses the originals its appearance drew, outside the mark too, until E12d removes such annotations whole
  - resources nothing draws stay in every dictionary but the marked pages' own ([#991](https://github.com/laudebugs/laminapdf/issues/991))
- [ ] Remove the gate
- [ ] SDK surface, example, `fixtures/ops/v1/` sample
- [ ] Docs, including the security notes on redaction (what it removes, what it refuses, the residual leaks of E12 plan §3.2)
- [ ] Re-tag the `Added in` lines of everything the `cfg` kept out of published builds (`ApplyRedactions`, `PlacedText`, `Removal::placed`) with the release that ships them

## Acceptance criteria

- [ ] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [ ] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock, usage rights) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `ApplyRedactions` (`Document`, barrier, `requires_rewrite`): `RequiresRewrite` on unsigned files and `Conflict` on every signed fixture
- [ ] The SDK's Node tests apply, verify and save a redaction on a plan §10 fixture, and the saved file holds no marker

## Post-merge checks

None.

## Tests

- The library-parity tests; the SDK's Node tests

## Docs to update

- User help: redaction in the library guide
- `docs/agents/api-reading-and-editing.md` and `api-bindings.md`: the op and the functions; `commands.md`: the `cfg` step removed
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
