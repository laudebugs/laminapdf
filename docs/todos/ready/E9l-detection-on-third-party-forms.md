# E9l — Field detection on third-party forms

| Field | Value |
| --- | --- |
| ID | `E9l` |
| Status | `ready` |
| Plan | [E9 plan §10](../../plans/editor/e9-form-authoring.md#10-decisions-on-the-open-questions) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9d](../done/E9d-automatic-field-detection.md) |
| ADRs | Follows [0030](../../decisions/0030-extraction-output-and-model-plugins.md) |
| Branch | `feat/e9l-detection-on-third-party-forms` |
| PR title | `feat(extract): find more fields on third-party flat forms` |
| Size | M (200–400 of code; the labelled set beyond) |
| PR | — |

## Goal

Field suggestions reach a precision and a recall of at least 0.85 on third-party forms alone, and on a form the rules were not tuned on, or the plan records why they can't. E9d measured 0.845 and 0.840 on SBA 413 and five IRS forms (the IRS forms alone 0.76 and 0.74) and 0.73 and 0.75 on the held-out IRS form SS-4.

## Context

- [E9 plan §10, question 1](../../plans/editor/e9-form-authoring.md#10-decisions-on-the-open-questions): the numbers and the failing cases
- [E9d](../done/E9d-automatic-field-detection.md): the detector, `fixtures/forms/flat/` and its test

## Scope

**In scope**

- Widgets that cover only the lower half of a table cell; cells open at the page margin; widgets laid over a caption
- Text tables on instruction pages that look like captioned cells
- Round radio buttons (curved closed subpaths of 6 to 26 points)
- A labelled set with real radio, signature and date fields, so those kinds are measured and not counted as text
- Replace `forms::geom::R` with `RectPt` and one shared overlap helper
- A new held-out form, since the first one is now tuned on

**Out of scope** (and which todo covers it)

- The review interface → [E9i](../ongoing/E9i-field-detection-review-ui.md)
- A model → an ADR 0030 amendment, only if the rules fall short again

**Editor facts**

- **Operations shipped:** none
- **Crates and packages:** `laminapdf-extract`
- **`Op` variants:** none
- **`SaveConstraint`:** none
- **Web vs desktop:** identical
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] The misses above
- [ ] Labelled set for radio, signature and date
- [ ] A new held-out form, reported unmodified
- [ ] `RectPt` in place of `R`

## Acceptance criteria

- [ ] Precision ≥ 0.85 and recall ≥ 0.85 on the third-party forms of `fixtures/forms/flat/`, and the new held-out form's score reported beside them
- [ ] Each source's floor in `tests/field_suggest.rs` is its measured score, rounded down

## Post-merge checks

None.

## Tests

- The metrics test over the labelled set
- Unit tests on synthetic pages for each new rule

## Docs to update

- [E9 plan §10](../../plans/editor/e9-form-authoring.md#10-decisions-on-the-open-questions), the guide's accuracy sentence and the crate README

## Risks and open questions

- Rules tuned on the same forms again overfit; keep a form out of the tuning each time

## Definition of done

- [ ] Claimed: the work PR moved this file `ready/` → `ongoing/` in its first commit
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) for what readers see
- [ ] `/code-review` process followed, and `/writing-review` on the PR's prose
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR
