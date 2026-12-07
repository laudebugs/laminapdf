# E9m — Form design: the gaps E9c left

| Field | Value |
| --- | --- |
| ID | `E9m` |
| Status | `done` |
| Plan | [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9c](./E9c-form-design-mode.md) |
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

- [x] The phone rule, with a test at phone width.
- [x] Caption and seed values read back, then edited, each one step.
- [x] A widget print-flag op and its inspector switch.
- [x] Touch: 44 px handles, and an e2e on a touch device profile.
- [x] Run the form design e2e in Firefox, and with a screen reader on each shell, and record what was found (see As built: no screen reader run).

## Acceptance criteria

- [x] On a phone, Form design is absent and More says why.
- [x] A button's text and a signature field's seed values round-trip through save and reopen.
- [x] The form design e2e passes in Chromium, Firefox and WebKit.

## Post-merge checks

None.

## Tests

Playwright in `apps/web/e2e/forms-design.e2e.test.ts`; Vitest for the readers of caption and seed values.

## Docs to update

P05's "As built (E9c, web)" note, the help page "Design a PDF form".

## Risks and open questions

Reading a caption back needs a field of `FormField`, which is in the wasm DTO.

## As built

- **Print.** `UpdateFieldDef` takes `print`, which sets or clears the Print flag of every widget of a field of any kind as one step. A `/F` written as a whole real keeps its other flags. On PDF/A the change is reported as `pdfa-annot-flags`, as for other annotations, and the inspector's switch only makes a hidden field print there.
- **Caption and seed values.** `Widget::caption` reads `/MK /CA` back (for a check box or radio button it is the ZapfDingbats symbol). The inspector edits a button's text and a signature field's reasons, and whether one is required; each edit is one step, and a change sends only what changed, so a quick reasons edit and switch click don't undo each other.
- **Phone.** Form design's commands leave a phone; More shows "Form design on a larger screen", off, with the reason, and a window narrowed to a phone while the mode is on goes back to Edit.
- **Touch.** On a coarse pointer the handles' targets are 44 px and sit outside the field, so a finger on the field still moves it. The e2e runs on a touch profile (1180×820, `hasTouch`).
- **Dark mode.** The gallery shows only `@laminapdf/ui`, and the page layer is the viewer's, so it has no gallery state. An e2e runs axe over form design in the dark theme with handles shown instead.
- **Date tool.** It needs a field made with its format in one step, which no op does: moved to [E9n](../ongoing/E9n-date-field-tool.md).
- **Browsers and screen readers.** The form design e2e passed locally in Chromium; CI's reader e2e runs it in Chromium, Firefox and WebKit. No screen reader run was possible in this session's container. The new controls are labelled switches and text areas in named groups, and axe passes in both themes.
- **Found on the way.** `CommittedText`'s `area` prop rendered a one-line input; it now renders a text area.

## Definition of done

- [x] Claimed: the work PR moved this file `ready/` → `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it
- [x] `/code-review` process followed, and `/writing-review` on the PR's prose
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR
