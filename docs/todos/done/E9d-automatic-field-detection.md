# E9d — Suggest fields on flat forms

| Field | Value |
| --- | --- |
| ID | `E9d` |
| Status | `done` |
| Plan | [E9 plan §2.5](../../plans/editor/e9-form-authoring.md#25-automatic-field-detection) ([full-editor §E9](../../plans/full-editor.md#e9-form-authoring)) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E7c](./E7c-content-ir.md), [E8g](./E8g-form-data-and-flatten.md), [E9a](./E9a-form-authoring-feature-plan.md) |
| ADRs | Follows [0030](../../decisions/0030-extraction-output-and-model-plugins.md) |
| Branch | `feat/e9d-automatic-field-detection` |
| PR title | `feat(extract): suggest fields on flat forms` |
| Size | M (200–400 of code; the labelled set beyond) |
| PR | [#872](https://github.com/laudebugs/laminapdf/pull/872) |

## Goal

`suggest_fields(page)` in `laminapdf-extract` suggests fields on a flat form from ruling lines, boxes, underscores and label text, with rules only (E9 plan §10, question 1). The labelled set measures it, so the round knows how good the suggestions are before any screen shows them.

## Context

- [E9 plan §2.5 and §10](../../plans/editor/e9-form-authoring.md#25-automatic-field-detection)
- [03 §8.4 Table extraction](../../research/pdf/03-text-and-fonts.md#84-table-extraction): ruling-line techniques
- [ADR 0030](../../decisions/0030-extraction-output-and-model-plugins.md) §6: rules in the core, models as plug-ins
- `laminapdf-extract`'s `tables/edges.rs`: the ruling lines to reuse

## Scope

**In scope**

- `suggest_fields` and `FieldSuggestion` (kind, box, label, reason) in a new `forms` module
- `fixtures/forms/flat/` from `tools/fixtures/flat_forms.py`, with provenance
- Precision and recall, reported by a test

**Out of scope** (and which todo covers it)

- The review interface → [E9i](../ongoing/E9i-field-detection-review-ui.md)
- A model → an ADR 0030 amendment, only if the rules fall short (E9 plan §10, question 1)

**Editor facts**

- **Operations shipped:** none (assists E.01–E.03 authoring)
- **Crates and packages:** `laminapdf-extract`, `laminapdf`, `@laminapdf/sdk`
- **`Op` variants:** none; suggestions become `CreateField` when accepted
- **`SaveConstraint`:** none: it changes nothing
- **Web vs desktop:** identical
- **Server features:** none: detection runs on the device
- **Capability-matrix rows to flip:** none

## Tasks

- [x] Detector
- [x] Labelled set
- [x] Metrics test
- [x] Façade and SDK (`suggest_fields`, `suggestFields`)

## Acceptance criteria

- [x] Precision ≥ 0.85 and recall ≥ 0.70 on the tuned set (`fixtures/forms/flat/*.pdf`, not `held-out/`; see Outcome), a suggestion counting as right when its kind matches and its box overlaps the original field's with an intersection over union ≥ 0.5
- [x] Areas existing widgets cover get no suggestion
- [x] The extract module stays within its ADR 0016 §6 budget, raised for the detector (extract +17,700 B gzip, text +19,400 B; CI measured 2,140,874 and 2,592,420)

## Post-merge checks

None.

## Tests

- Unit tests on synthetic pages
- The metrics test over the labelled set
- A `field_suggest` fuzz target

## Docs to update

- API docs: suggesting fields
- [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos), [full-editor §E9](../../plans/full-editor.md#e9-form-authoring) and its §10 to-dos

## Risks and open questions

- If the rules measure below the targets, record the numbers and the failing cases in the E9 plan §10 before deciding on a model

**Outcome.** The targets hold as written on `fixtures/forms/flat/` (precision 0.865, recall 0.861), but only with the four forms the script drew, which score 1.00. Third-party forms alone score 0.845 and 0.840 (the IRS forms 0.76 and 0.74), and the held-out IRS form SS-4 scores 0.73 and 0.75, so the precision target isn't met on forms the rules weren't fitted to. The numbers, the failing cases and the follow-up (round radio buttons, half-height cell widgets, cells open at the margin, instruction-page tables, a real-label set for date, signature and radio) are in the E9 plan §10, and [E9l](../ready/E9l-detection-on-third-party-forms.md) takes the follow-up. `geom::R` (the detector's rectangle of plain `f64`s) still duplicates `RectPt`: replacing it means rewriting the detector's arithmetic and was left for E9l.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (one self-review at takeover: no findings, so no second review), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green (all checks and workflow runs on f949b0bc1; two flakes re-run: the macOS desktop e2e and the sdk WebKit export download)
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
