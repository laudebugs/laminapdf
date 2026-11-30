# E9f — Signature fields, with locks and seed values

| Field | Value |
| --- | --- |
| ID | `E9f` |
| Status | `done` |
| Plan | [E9 plan §2.2](../../plans/editor/e9-form-authoring.md#22-signature-fields) ([full-editor §E9](../../plans/full-editor.md#e9-form-authoring)) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9e](./E9e-field-configuration-ops.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e9f-signature-fields` |
| PR title | `feat(forms): create signature fields` |
| Size | M (200–400 of code) |
| PR | [#880](https://github.com/laudebugs/laminapdf/pull/880) |

## Goal

Unsigned signature fields that E10 signs: visible or invisible, with an optional `/Lock` (the fields locked once it is signed) and `/SV` seed values. People prepare a form for signing before anyone signs it.

## Context

- **Design (Paper):** [P05 Form design mode](../../design/paper/forms.md#p05-form-design-mode). Build to match it; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E9 plan §2.2](../../plans/editor/e9-form-authoring.md#22-signature-fields)
- [04 §8.1](../../research/pdf/04-interactive-security.md#81-objects-involved): signature objects
- ISO 32000-2 §12.7.5.5 (signature fields, `/Lock`, seed values) and §12.7.3 (`/SigFlags`)

## Scope

**In scope**

- `FieldSpec::Signature` in `CreateField`; `lock` and `seed` in `UpdateFieldDef`
- `/SigFlags` bit 1 on the first signature field
- The empty signature box appearance
- `TerminalField::lock` and `TerminalField::seed` read back

**Out of scope** (and which todo covers it)

- Signing, FieldMDP transforms and certification → [E10f](../ongoing/E10f-certification-and-locking.md)
- The interface → [E9c](../ready/E9c-form-design-mode.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `E.15`
- **Crates and packages:** `laminapdf-model`, `laminapdf-ops`, `laminapdf-build`, `laminapdf`, `@laminapdf/sdk`
- **`Op` variants:** `CreateField` and `UpdateFieldDef` gain signature fields; `CreateField` with a signature is class `Signature`, `UpdateFieldDef` stays `Document` ([E9 plan §2.2](../../plans/editor/e9-form-authoring.md#22-signature-fields))
- **`SaveConstraint`:** as [E9 plan §5](../../plans/editor/e9-form-authoring.md#5-saving-and-the-save-constraint)
- **Web vs desktop:** identical
- **Server features:** none
- **Capability-matrix rows to flip:** `E.15` → `round-trip` (core, pdf)

## Tasks

- [x] Model types and read-back
- [x] Ops and appearance
- [x] `signature-field-locked.pdf` in `fixtures/signed/make.py`
- [x] pyHanko check

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is on `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc or TSDoc, a runnable example, tsify types and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Property tests: for every new op, apply then undo leaves the overlay empty and the next save is byte-identical (ADR 0006 §3); redo re-applies the same bytes
- [x] Every new op reports its class (`Signature` for a new invisible signature field, else `Document`) and `requires_rewrite` false; a test per op runs `planner.would_violate(&op)` on the signed fixtures (approval, DocMDP P1, P2, P3, `locked.pdf`, `form-locked-include.pdf`, the UR3 files) and asserts [E9 plan §5](../../plans/editor/e9-form-authoring.md#5-saving-and-the-save-constraint)'s verdict, because a misclassified op is a security bug
- [ ] Round-trip: open, op, save, reopen in Lamina PDF, pdf.js and PDFium keeps the change and everything else (pages, outline, annotations, fields, structure facts in `expected.json`); `qpdf --check` is clean
- [x] pyHanko's difference analysis accepts a new visible and a new invisible signature field on `certified-p2.pdf`, or the visible one becomes class `Document` and the E9 plan §10 records why
- [x] pyHanko signs a created field (visible and invisible) and validates it; it reads the `/Lock` and `/SV` written

## Outcome

- `FieldSpec::Signature { lock, seed }` in `CreateField`, and `lock` and `seed` in `UpdateFieldDef`, are built and exposed in the library and the SDK; `TerminalField::lock` and `seed` read them back (the SDK's form field carries them in the shape the ops take). `/SigFlags` bit 1 is set by the first signature field. A visible field gets the empty box, an invisible one (a rectangle of no size) none.
- **The class follows pyHanko's verdict.** pyHanko 0.38.0 accepts a new invisible signature field on `certified-p2.pdf` (level `FORM_FILLING`) and refuses a new visible one (`OTHER`: it is "only allowed after an approval signature, not a certification signature", which its source calls stricter than Acrobat). So only an invisible signature field is class `Signature`; a visible one is `Document`, and the E9 plan §2.2, §5 and §10 (question 10) record it. On `approval.pdf` pyHanko accepts both. Acrobat's own verdict on a visible field on a certified file is unchecked.
- pyHanko reads the `/Lock` and `/SV` the library wrote, signs each created field (the visible one, which names `name` and `agree` and has seed values, and an invisible one) and validates the signatures: `crates/laminapdf/tests/signed_gating.rs` writes the files and `fixtures/signed/check_saved.py` checks them (`created/`, and the new revisions in `allowed/`). Signed in one file, the second signature makes pyHanko report changes to a locked field's appearance streams, as it does for a file it wrote itself, so each field is signed on its own.
- Planner verdicts are asserted in `crates/laminapdf-save/tests/authoring_signature_ops.rs` on `approval.pdf`, `certified-p1.pdf`, `certified-p2.pdf`, `certified-p3.pdf`, `form-certified-p2.pdf`, `locked.pdf`, `form-locked-include.pdf`, `form-locked-exclude.pdf`, the three usage-rights files and `signature-field-locked.pdf` (the unsigned lock binds nothing), before the op applies and at save time. The UR3 reading is ADR 0007 §13's: the class rule and `/Form /Add`.
- Round-trip (the library's own reopen) is asserted by the round-trip suite and the SDK tests; `qpdf --check` was run by hand on the three signature goldens and on the pyHanko fixture. pdf.js and PDFium were not run, so the round-trip criterion's tool half stays unticked until the full lane does.
- **Review fixes.** `/Lock` and `/SV` are overwritten or freed only when the object is that kind of dictionary and the field's entry is the only reference to it in the file, by the reference index read once per op (a lock pointing at the catalog, a dictionary shared with a signed field, a parent or the field's other entry, such as one `<< >>` object for both, is left alone and a new object written); when the references can't be listed nothing is owned. A name with a period is no class `Signature` case. A certification in a lock or seed value is refused in a certified or signed file. `/SV /V` is 2 with an `/MDP`.
- **Tests of ownership.** `signature_fields.rs`: the catalog as `/Lock`, a seed dictionary shared with a signed field, one object as both entries, a lock a parent also holds, and the file's own lock overwritten in place and freed; `authoring_signature_props.rs` runs `signed/signature-field-locked.pdf` through random steps and a fixed undo/redo test, covering the in-place overwrite and the freed object; `form_signatures.rs` checks the freed object's number is gone from the new revision.
- **What stays untested.** `UpdateFieldDef`'s lock and seed values are applied on `approval.pdf`, `certified-p1/p2/p3.pdf`, `locked.pdf`, `form-locked-include.pdf` and `form-certified-p2.pdf`; on the three usage-rights files only the verdict before the op is asserted, for a field they lack, since they hold no signature field to apply it to. `form-locked-exclude.pdf` and `locked-page1.pdf` have no verdict test for the update. The visible field's pyHanko refusal was measured by hand and no artefact commits it (the planner now refuses to save that file); Acrobat is unchecked. The visible and invisible fields are not read by PDFium or pdf.js.
- E10j's risks note that the signing flow must follow `/SV`.

## Post-merge checks

None.

## Tests

- Unit tests for `/Lock` actions, `/SV` entries and `/SigFlags`
- pyHanko round-trip in `fixtures/signed/check_saved.py`

## Docs to update

- [E9 plan §7](../../plans/editor/e9-form-authoring.md#7-todos), [full-editor §E9](../../plans/full-editor.md#e9-form-authoring) and its §10 to-dos
- `docs/capabilities/README.md` via `cargo xtask capabilities`

## Risks and open questions

- E10's signing flow must follow `/SV`; note it in E10j if E10b's plan doesn't

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
