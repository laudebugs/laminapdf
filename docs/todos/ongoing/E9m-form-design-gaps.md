# E9m — Form design: the gaps E9c left

| Field | Value |
| --- | --- |
| ID | `E9m` |
| Status | `ongoing` |
| Plan | [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9c](../done/E9c-form-design-mode.md) |
| ADRs | Follows [0010](../../decisions/0010-platform-adapter.md), [0024](../../decisions/0024-app-shell-ux.md) |
| Branch | `feat/e9m-form-design-gaps` |
| PR title | `feat(ui): finish form design's inspector and phone rules` |
| Size | M (200–400) |
| PR | [#1022](https://github.com/laudebugs/laminapdf/pull/1022) |

## Goal

Close what [E9c](../done/E9c-form-design-mode.md) records under "As built" as left out of P05, and the checks it could not run.

## Context

- [P05 Form design mode](../../design/paper/forms.md#p05-form-design-mode) and its "As built (E9c, web)" note list each departure.
- [E9 plan §6](../../plans/editor/e9-form-authoring.md#6-differences-between-the-shells) says Form design is not offered on a phone.

## Scope

**In scope**

- Withdraw Form design on a phone: "Form design needs a larger screen" in More, and no Tools ▾ entry.
- A push button's text and a signature field's seed values in the inspector; the ops exist, but the field's caption and seed values must be read back first.
- "Hidden when printed", once an op sets a widget's print flag.
- A dark-mode state for the page layer in the gallery.
- Touch handles of 44 px on a tablet, and a touch run of the e2e.

**Out of scope**

- Format, validation, calculation and tab order → [E9h](../done/E9h-behaviour-and-tab-order-ui.md). Detection → [E9i](../ready/E9i-field-detection-review-ui.md).

## Tasks

- [ ] The phone rule, with a test at phone width.
- [ ] Caption and seed values read back, then edited, each one step.
- [ ] A widget print-flag op and its inspector switch.
- [ ] Touch: 44 px handles, and an e2e on a touch device profile.
- [ ] Run the form design e2e in Firefox, and with a screen reader on each shell, and record what was found.

## Acceptance criteria

- [ ] On a phone, Form design is absent and More says why.
- [ ] A button's text and a signature field's seed values round-trip through save and reopen.
- [ ] The form design e2e passes in Chromium, Firefox and WebKit.

## Post-merge checks

None.

## Tests

Playwright in `apps/web/e2e/forms-design.e2e.test.ts`; Vitest for the readers of caption and seed values.

## Docs to update

P05's "As built (E9c, web)" note, the help page "Design a PDF form".

## Risks and open questions

Reading a caption back needs a field of `FormField`, which is in the wasm DTO.

## Definition of done

- [ ] Claimed: the work PR moved this file `ready/` → `ongoing/` in its first commit
- [ ] The change follows the guidelines that apply to it
- [ ] `/code-review` process followed, and `/writing-review` on the PR's prose
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR
