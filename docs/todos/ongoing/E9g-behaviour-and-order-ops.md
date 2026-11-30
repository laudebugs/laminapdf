# E9g — Write format, validation and calculation helpers; calculation and tab order

| Field | Value |
| --- | --- |
| ID | `E9g` |
| Status | `ongoing` |
| Plan | [E9 plan §2.3](../../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order) ([full-editor §E9](../../plans/full-editor.md#e9-form-authoring)) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E8f](../done/E8f-declarative-behaviour.md), [E9b](../done/E9b-field-creation-ops.md) |
| ADRs | Follows [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0021](../../decisions/0021-pdf-javascript-policy.md) |
| Branch | `feat/e9g-behaviour-and-order-ops` |
| PR title | `feat(forms): write field behaviours, calculation and tab order` |
| Size | L (400–800 of code) |
| PR | [#883](https://github.com/laudebugs/laminapdf/pull/883) |

## Goal

`SetFieldBehaviour` writes Acrobat's format, validation and calculation helpers as JavaScript actions built from typed values (ADR 0021 §4), so a field formats and totals the same in Lamina PDF and Acrobat. `SetCalculationOrder` sets `/CO`, and `SetTabOrder` sets a page's tab order.

## Context

- [E9 plan §2.3](../../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order)
- [ADR 0021](../../decisions/0021-pdf-javascript-policy.md) §2 and §4: the helper list and writing helpers as data
- [04 §3.3](../../research/pdf/04-interactive-security.md#33-calculation-order-and-scripts)
- ISO 32000-2 §12.6.3 (`/AA` triggers), §12.6.4 (JavaScript actions), §12.7.3 (`/CO`), §12.5.1 (`/Tabs`); ISO 14289-1 §7.18.3; ISO 19005-2 §6.6

## Scope

**In scope**

- The helper-call writer beside E8f's recogniser, and its write-then-recognise property test
- `SetFieldBehaviour`, `SetCalculationOrder`, `SetTabOrder`
- Codes `tab-order-needs-structure` and `tab-order-invalid`; `pdfa-field-actions` (from E9b) for helpers on PDF/A files

**Out of scope** (and which todo covers it)

- The interface → [E9h](../ready/E9h-behaviour-and-tab-order-ui.md)
- Custom tab order in files that claim PDF/UA-1 → E15b (E9 plan §10, question 6)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `E.07`, `E.08`, `E.09`
- **Crates and packages:** `laminapdf-model`, `laminapdf-ops`, `laminapdf`, `@laminapdf/sdk`
- **`Op` variants:** `SetFieldBehaviour`, `SetCalculationOrder`, `SetTabOrder` (class `Document`)
- **`SaveConstraint`:** as [E9 plan §5](../../plans/editor/e9-form-authoring.md#5-saving-and-the-save-constraint)
- **Web vs desktop:** identical
- **Server features:** none
- **Capability-matrix rows to flip:** `E.07`, `E.08` → `round-trip` (core, pdf) with authoring tests added to E8f's; `E.09` → `round-trip` (core, pdf)

## Tasks

- [x] Writer and property test
- [x] `SetFieldBehaviour`
- [x] `SetCalculationOrder`
- [x] `SetTabOrder`
- [x] `behaviours.pdf` fixture
- [x] Façade, SDK, example (a total field), frozen samples

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is on `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc or TSDoc, a runnable example, tsify types and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Property tests: for every new op, apply then undo leaves the overlay empty and the next save is byte-identical (ADR 0006 §3); redo re-applies the same bytes
- [x] Every new op reports class `Document` and `requires_rewrite` false; a test per op runs `planner.would_violate(&op)` on the signed fixtures (approval, DocMDP P1, P2, P3, `locked.pdf`, `form-locked-include.pdf`, the UR3 files) and asserts [E9 plan §5](../../plans/editor/e9-form-authoring.md#5-saving-and-the-save-constraint)'s verdict, because a misclassified op is a security bug
- [ ] Round-trip: open, op, save, reopen in Lamina PDF, pdf.js and PDFium keeps the change and everything else (pages, outline, annotations, fields, structure facts in `expected.json`); `qpdf --check` is clean
- [x] Every behaviour written is recognised back unchanged (property test and the `af_write` fuzz target)
- [ ] pdf.js formats, validates and calculates the written fields as Lamina PDF does on `behaviours.pdf`

## Outcome

- **The writer.** `FieldBehaviour::helper_calls` (`laminapdf-model`, `forms/behaviour/write.rs`) writes a behaviour as the calls Acrobat writes, each under its `/AA` trigger: `AFNumber_Format` and `AFNumber_Keystroke` with the same six arguments, `AFPercent_Format` (a third argument only for "percent first") and `AFPercent_Keystroke`, `AFDate_FormatEx` and `AFDate_KeystrokeEx`, `AFTime_Format` by index for the four standard patterns and `AFTime_FormatEx` for others, `AFSpecial_Format` and `AFSpecial_Keystroke`, `AFRange_Validate(true, min, true, max)` (`false, 0` for an open end) and `AFSimple_Calculate("SUM", new Array ("a", "b"))`. Every string is a quoted literal with the quote, backslash and control characters escaped; nothing is joined from text.
- It returns `None` for what the recogniser couldn't read back (over 20 decimals, an empty or over-long pattern, a bound that isn't finite, no calculation fields, a script over 32 KiB).
- `tests/behaviour_write.rs` writes 400 random behaviours of every kind and reads each back through a document under its trigger, and the `af_write` fuzz entry does the same for every behaviour read from a fuzzed script (it found that a script holds a PDF text string, so the harness stores one as the ops do). Not run: the `af_write` target under `cargo +nightly fuzz`; its entry ran on the seeds in `tests/regressions.rs`.
- **Spelling.** The calls follow Adobe's *JavaScript for Acrobat API Reference* (`AFNumber_Format`, `AFPercent_Format`, `AFDate_FormatEx`, `AFTime_Format`, `AFSpecial_Format`, `AFRange_Validate`, `AFSimple_Calculate`) and the shapes `fixtures/forms/scripts.pdf` holds, which E8f's reader and pdf.js read; the writer's tests record each call. No file Acrobat saved was compared with Lamina PDF's output, and Acrobat didn't open one.
- **`SetFieldBehaviour`** (`forms/author/behaviour.rs`): `format`, `validate` and `calculate` are each absent, `null` or set. It writes direct action dictionaries into a new direct `/AA` on the field's own object (an `/AA` or action object that other objects share is never changed, only left behind), takes the field's kid widgets' own entries for the triggers it writes off (the reader starts at the widget), adds the field to the end of `/CO` or takes it out, and redraws a held value.
- A script that isn't a helper call in a trigger it writes, on the field or any of its widgets, is replaced and reported as the `field-script-replaced` warning (field and key). A PDF/A file refuses setting any helper (`pdfa-field-actions`); clearing works. A trigger a field above holds can't be cleared from below, the format's `K` included (`invalid-op`). It refuses a signature field, a kind without a format, a calculation that reads no field, its own field, a field above it, a field the form lacks or a bad name, and `min` above `max`.
- **`SetCalculationOrder`** takes exactly the fields that have a `C` action of any kind (`Document::calculates`), each once, and writes `/CO` as a direct array (removed for none).
- **`SetTabOrder`**: `rows`, `columns`, `structure` (`tab-order-needs-structure` on an untagged file) and `custom` (reorders the page's widgets in `/Annots`, other annotations keep their places; `/Tabs /A` in a PDF 2.0 file, and no `/Tabs` below it, since `/A` is not in ISO 32000-1; `tab-order-invalid` for a list that misses, repeats or adds a widget). A file that claims PDF/UA-1 takes only `structure` (E9 plan §10, question 6). Acrobat's and pdf.js's reading of `/Tabs /A` are unchecked.
- **Planner (ADR 0007 §13).** `SetFieldBehaviour` names its field; the other two keep the class rule. `crates/laminapdf-save/tests/authoring_behaviour_ops.rs` asserts the verdicts before the op applies and at save time on `approval.pdf`, `certified-p1/p2/p3.pdf`, `form-certified-p2.pdf`, `locked.pdf`, `locked-page1.pdf`, `form-locked-include.pdf`, `form-locked-exclude.pdf`, `scripts-locked-total.pdf` (a locked total) and the three usage-rights files. An empty calculation order changes nothing on a form that has no calculation, so there only the verdict before the op is asserted.
- **Tests.** `crates/laminapdf-ops/tests/behaviour_ops.rs` (every format, validation, calculation, replacement, the kid widget, refusals, undo and redo, the frozen samples and `behaviour-log.json`); `authoring_behaviour_props.rs` (random steps on `scripts.pdf`, `tabs.pdf`, `invoice.pdf` and `blank-page.pdf`, bases that already hold scripts, `/CO` and `/Tabs`, undo to the base's bytes and redo to the same bytes); the round-trip suite's `authored_behaviour` case; the façade's `form_behaviours.rs` and the `add_a_total` example; `packages/sdk/test/behaviours.test.ts`.
- **Capabilities.** E.09 flips to `round-trip` in `core` (the round-trip suite's `authored_behaviour` case) and `pdf` (`packages/sdk/test/behaviours.test.ts`, run here against a local WASM build); E.07 and E.08 were `round-trip` already from E8f's fill tests and gain these authoring tests. Their PDFium and pdf.js halves wait for the full lane.
- **Not done here.** pdf.js's and PDFium's reading of `behaviours.pdf` and of the round-trip suite's outputs, and `qpdf --check` on them, were not run (so the round-trip and pdf.js criteria stay unticked); `fixtures/golden/forms/authoring/behaviours.pdf` is a golden of Lamina PDF's own output, and `tools/differential/forms.mjs` has not recorded pdf.js's values for it. Acrobat was not available. The WASM size budgets are raised from the CI numbers once CI reports them.

## Post-merge checks

None.

## Tests

- Unit tests per helper and parameter, `/CO` permutations, each `/Tabs` value and refusal
- `af_write` fuzz target
- Displayed values vs pdf.js

## Docs to update

- [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos), [full-editor §E9](../../plans/full-editor.md#e9-form-authoring) and its §10 to-dos
- `docs/capabilities/README.md` via `cargo xtask capabilities`

## Risks and open questions

- Acrobat's exact spelling of each helper call is the reference; record the source of each in the writer's tests

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
