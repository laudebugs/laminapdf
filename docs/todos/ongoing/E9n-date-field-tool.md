# E9n — Form design: the Date tool

| Field | Value |
| --- | --- |
| ID | `E9n` |
| Status | `ongoing` |
| Plan | [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9m](../done/E9m-form-design-gaps.md) |
| ADRs | Follows [0021](../../decisions/0021-pdf-javascript-policy.md) |
| Branch | `feat/e9n-date-field-tool` |
| PR title | `feat(ops): draw a date field in one step` |
| Size | S (< 200) |
| PR | — |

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

- [ ] Choose between a format on `CreateField` and a name reference in a batch, and write the choice in the E9 plan.
- [ ] The op change, its wire sample and tests in `laminapdf-ops`.
- [ ] The web reader's Date tool, and its e2e in `apps/web/e2e/forms-design.e2e.test.ts`.

## Acceptance criteria

- [ ] Drawing with the Date tool makes one undo step, and the field shows a date format in the inspector and after save and reopen.

## Post-merge checks

None.

## Tests

`crates/laminapdf-ops/tests/field_authoring.rs` for the op; the form design e2e for the tool.

## Docs to update

P05's "As built" notes, the help page "Design a PDF form".

## Risks and open questions

A format on `CreateField` duplicates `SetFieldBehaviour`'s writer unless both call one function.
