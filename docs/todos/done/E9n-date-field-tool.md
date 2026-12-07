# E9n — Form design: the Date tool

| Field | Value |
| --- | --- |
| ID | `E9n` |
| Status | `done` |
| Plan | [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9m](./E9m-form-design-gaps.md) |
| ADRs | Follows [0021](../../decisions/0021-pdf-javascript-policy.md) |
| Branch | `feat/e9n-date-field-tool` |
| PR title | `feat(ops): draw a date field in one step` |
| Size | S (< 200) |
| PR | [#1023](https://github.com/laudebugs/laminapdf/pull/1023) |

## Goal

Turn on form design's **Date** tool. A date field is a text field with a date format, and drawing one has to be one undo step, as every other tool's field is.

## Context

- [P05 Form design mode](../../design/paper/forms.md#p05-form-design-mode): the Date tool is drawn disabled, and its "As built (E9h, web)" note says why.
- The web reader makes a field with `createField`, then sets its format with `setFieldBehaviour`, which names the field by its ID. The ID is only known once `createField` has run, and the edit session has no way to make two applies one step.

## Scope

**In scope**

- A way to make a text field with a date format in one op or one batch: `CreateField` taking an optional format, or `setFieldBehaviour` naming a field made earlier in the same batch.
- The Date tool on in the web reader: it draws a text field with the first date pattern the Format section offers, as one step.

**Out of scope**

- Detection of date fields → [E9l](../ready/E9l-detection-on-third-party-forms.md).

## Tasks

- [x] Choose between a format on `CreateField` and a name reference in a batch, and write the choice in the E9 plan.
- [x] The op change, its wire sample and tests in `laminapdf-ops`.
- [x] The web reader's Date tool, and its e2e in `apps/web/e2e/forms-design.e2e.test.ts`.

## Acceptance criteria

- [x] Drawing with the Date tool makes one undo step, and the field shows a date format in the inspector and after save and reopen.

## Post-merge checks

None.

## Tests

`crates/laminapdf-ops/tests/field_authoring.rs` for the op; the form design e2e for the tool.

## Docs to update

P05's "As built" notes, the help page "Design a PDF form".

## Risks and open questions

A format on `CreateField` duplicates `SetFieldBehaviour`'s writer unless both call one function.

## As built

- **The choice.** `CreateField` takes an optional `format`, which it writes by applying `SetFieldBehaviour` to the field it has just made, so both ops share one writer (the risk above). A batch whose later op names a field made earlier was rejected; the E9 plan §10, question 4, says why.
- **Checks.** The format is checked before anything is written: a text field or combo box only, a pattern that reads back, and no PDF/A claim (`pdfa-field-actions`).
- **Usage rights.** A UR3 signature's `/Form /Add` covers a new field but not a format's scripts, so a `CreateField` with a format is judged by its class, as `SetFieldBehaviour` is (`crates/laminapdf-save/tests/authoring_ops.rs`).
- **The tool.** Date draws a text field named `date_1` with `mm/dd/yyyy`, the first pattern of the Format section's list (`DATE_PATTERNS`, now exported by `@laminapdf/ui/editing`).
- **Not done.** On a PDF/A file the tool stays on and the engine refuses the field with a notice, since no command hook disables a tool per file. A copy of a field still drops its format, as it did before.
- **Sample.** `fixtures/ops/v1/create-field-date.json`.

