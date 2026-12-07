# E9h — Format, validation and calculation settings; tab order and accessible labels

| Field | Value |
| --- | --- |
| ID | `E9h` |
| Status | `done` |
| Plan | [E9 plan §2.3](../../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order) ([full-editor §E9](../../plans/full-editor.md#e9-form-authoring)) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9c](./E9c-form-design-mode.md), [E9g](./E9g-behaviour-and-order-ops.md) |
| ADRs | Follows [0007](../../decisions/0007-save-planner.md), [0021](../../decisions/0021-pdf-javascript-policy.md), [0024](../../decisions/0024-app-shell-ux.md) |
| Branch | `feat/e9h-behaviour-and-tab-order-ui` |
| PR title | `feat(ui): field behaviours, tab order and labels in form design` |
| Size | L (400–800 of code; e2e specs beyond) |
| PR | [#1021](https://github.com/laudebugs/laminapdf/pull/1021) |

## Goal

The rest of form design in the web reader: P05's Format, Validation and Calculation sections and its Calculation order dialog, and P06's tab-order view with badges, the ordered list, the order select, and the accessible-label tools (the unlabelled-field count, Use nearby text, the screen-reader preview).

## Context

- **Design (Paper):** [P05 Form design mode](../../design/paper/forms.md#p05-form-design-mode), [P06 Tab order and accessible labels](../../design/paper/forms.md#p06-tab-order-and-accessible-labels). Build to match them; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E9 plan §2.3 and §2.4](../../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order)

## Scope

**In scope**

- The inspector's Format, Validation and Calculation sections, disabled on PDF/A files
- The Calculation order dialog
- Tab order mode: badges, the list, the order select, clicking badges in sequence
- Labels: the count, Next field without a label, Use nearby text, the preview, the tagging checkbox

**Out of scope** (and which todo covers it)

- Detection → [E9i](../ongoing/E9i-field-detection-review-ui.md)
- The desktop → [E9j](../ready/E9j-desktop-form-design.md)
- Tagging fields Lamina PDF didn't create → [E15c](../ready/E15c-tagging-tools.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `E.07`, `E.08`, `E.09`, `L.06` (labels)
- **Crates and packages:** `@laminapdf/viewer`, `@laminapdf/ui`, `apps/web`
- **`Op` variants:** `SetFieldBehaviour`, `SetCalculationOrder`, `SetTabOrder`, `UpdateFieldDef` from the interface
- **`SaveConstraint`:** as [E9 plan §5](../../plans/editor/e9-form-authoring.md#5-saving-and-the-save-constraint)
- **Web vs desktop:** this todo is the web side
- **Server features:** none
- **Capability-matrix rows to flip:** `E.07`, `E.08`, `E.09` → `round-trip` (web); `L.06` is tagged at `write` (web) and flips in E15c

## Tasks

- [x] Behaviour sections
- [x] Calculation order dialog
- [x] Tab order mode
- [x] Label tools
- [x] Playwright specs tagged with capability IDs

## Acceptance criteria

- [x] e2e: give a field a currency format and a total, reorder tabs by clicking badges, label every field, save, and check the order and totals in pdf.js
- [x] A screen reader announces each new label (ARIA snapshot); axe reports no serious violation

## As built

- **Behaviour sections.** `DesignBehaviour` (`packages/ui/src/forms/design-behaviour.tsx`) draws Format, Validation and Calculation in the inspector of a text field, and Validation in a dropdown's. `apps/web/src/forms/design/behaviour.ts` turns the file's `FieldBehaviour` into what the sections show, and a change into one `setFieldBehaviour` op. A missing trigger is `null` from the wasm module, so it treats `null` and absent alike. On PDF/A each section's fieldset is disabled, with the reason above them.
- **Calculation order.** `calculation_order()` is new in `laminapdf-model`, the façade, the wasm module (`doc.calculationOrder()`) and the viewer client: `/CO` first, then any calculated field it misses. `CalculationOrderDialog` moves a field up or down as one `setCalculationOrder`. Its button is in the Calculation section of a field with a calculation, and in the palette.
- **Tab order mode.** The toolbar's Tab order toggle pauses the field tools. `FormDesignLayer.setTabOrder(badges)` draws numbered badges, with a "No label" note, in an `aria-hidden` layer beside the widget buttons, so each button keeps its name; while it is on, a click selects the widget and calls `onPick`. `DesignTabOrderPanel` in the Fields tab shows the order select and the ordered list, with Move up and Move down on the selected stop (Alt with the arrows). `apps/web/src/forms/design/tabs.ts` makes the stops, the moves and the picked order, and every change is one `setTabOrder`.
- **Label tools.** `DesignLabelTools` is the inspector in tab order mode: the warning, the label, Use nearby text (`nearbyText` takes the nearest text run within an inch, and the words before the field on its line), what a screen reader will say, the tab stop number, the tagging checkbox for new fields (`createField`'s `tagged: false` when off), and Next field without a label. The toolbar's count of fields without a label shows in tab order mode. On a file that claims PDF/UA only Document structure is offered, with the reason, since `SetTabOrder` refuses the others there.
- **Tests.** Unit tests for the behaviour view, the ops, the stops, the moves, nearby text and the spoken preview; browser tests for the sections, the dialog, the list and the label tools; `apps/web/e2e/forms-design-behaviour.e2e.test.ts` for E.07, E.08, E.09 and L.06, with an ARIA snapshot of Fill & Sign naming each control by its new label and pdf.js reading the saved values and labels.
- **Robustness.** A behaviour, calculation-order, metadata or structure read that fails is reported and falls back, so the fields still show.
- **Departures** from P05 and P06 are in `docs/design/paper/forms.md`.

## Post-merge checks

None.

## Tests

- Vitest for the list and the dialogs
- Playwright in `apps/web/e2e/`

## Docs to update

- User help: tab order and labels
- [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos), [full-editor §E9](../../plans/full-editor.md#e9-form-authoring) and its §10 to-dos
- `docs/capabilities/README.md` via `cargo xtask capabilities`

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
