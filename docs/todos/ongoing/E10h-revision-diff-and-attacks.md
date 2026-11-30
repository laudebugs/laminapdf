# E10h — Revision diff analysis, modification warnings and attack-catalogue tests

| Field | Value |
| --- | --- |
| ID | `E10h` |
| Status | `ongoing` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10f](../done/E10f-certification-and-locking.md), [E10g](./E10g-signature-validation.md), [T2c](../done/T2c-reveal-command.md) |
| ADRs | Implements ADR 0020; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e10h-revision-diff-and-attacks` |
| PR title | `feat(sign): revision diff analysis and signature attack tests` |
| Size | L (600–1,500) |
| PR | [#893](https://github.com/laudebugs/laminapdf/pull/893) |

## Goal

Diff every revision after a signature at object level and classify changes (LTV, form fill, annotation, signature, other) under DocMDP/FieldMDP/Lock rules; flag redefinitions of anything reachable from rendering (shadow attacks), annotations added after certification (EAA), signature widgets overlaying content (SSA); and ship a regression corpus of USF/ISA/SWA/shadow/EAA/SSA files.

## Context

- **Design (Paper):** [G05 Revision diff and attack warnings](../../design/paper/sign-protect-redact.md#g05-revision-diff-and-attack-warnings). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [04 §8.7 Incremental updates after signing](../../research/pdf/04-interactive-security.md#87-incremental-updates-after-signing)
- [04 §8.8](../../research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research)
- [full-editor §8](../../plans/full-editor.md#8-risks) (external review before release)

## Scope

**In scope**

- Object diff over [T2c](../done/T2c-reveal-command.md)'s revision index (`laminapdf_cos::Document::revision_index`), shared with E14b
- Classifier. The "LTV" class (a revision that only adds `/DSS` data and/or a `/DocTimeStamp` signature) is allowed at every DocMDP level, **including P1** (ISO 32000-2 §12.8.2.2.1, 2.0 errata §12.8.5.3; [04 §8.5](../../research/pdf/04-interactive-security.md#85-pades-baseline-levels-etsi-en-319-142-1-current-v121-2024-01)); it must match the planner rule in [E10e](../ready/E10e-timestamps-and-tsa-proxy.md), so both use one shared function in `laminapdf-sign`. A revision that mixes LTV additions with other changes is classified by the other changes
- Render-compare of signed revision vs current as an optional deep check
- Attack corpus generated from the papers' descriptions (scripts + provenance)

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `F.09` allowed changes after certification; `F.10` signature status and modification warnings
- **Crates and packages:** `laminapdf-sign`, `laminapdf-cos` (revisions)
- **`SaveConstraint`:** read-only
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `F.09` `write` → `round-trip` (core, pdf) (from the status E10f set); `F.10` → `read` (core, pdf) (web and desktop columns flip in [E10j](../ready/E10j-signature-ui.md))

## Tasks

- [x] Diff
- [x] Classifier
- [x] Attack corpus
- [x] Tests
- [x] `diff_revisions` and `signature_revision` in `laminapdf` and `@laminapdf/sdk` ([E10 plan §2.3](../../plans/editor/e10-signatures.md#23-reading-and-checking-f04-f07-f10))

## Acceptance criteria

- [x] Every attack file is reported as invalid or modified
- [x] Legitimate LTV and form-fill updates are classified as allowed; a DSS + document-timestamp revision on a DocMDP **P1** certified fixture is classified as allowed LTV, and a revision that adds DSS data plus any other object change on P1 is flagged

## Post-merge checks

None.

## Tests

- Attack corpus: built at test time by `crates/laminapdf-sign/tests/attacks.rs` (keys made at run time, so no signed binary is committed) and compared with pyHanko by `fixtures/signed/check_attacks.py`

## Docs to update

- Security notes
- [full-editor §E10](../../plans/full-editor.md#e10-signatures) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- Needs an external security review before release (plan §8)

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated

## Outcome

Built: the revision classifier in `laminapdf-sign` (`revdiff/`): the signed prefix and the file are read as two documents, walked from their trailers with each object in the context it is reached in, and judged by that context's rules; the result is `ModificationLevel::{None, PermittedLtv, FormFill, Annotations, Other(findings)}` on every `SignatureReport`, and `diff_revisions` lists each change with its class, reason and attack family. It fails closed (repaired file, `/Prev` chain that skips the signed revision, an object body no section lists, anything unreadable or over the work counter is `Other`), counts its work and never reads the verifier's answers. The tables are `laminapdf-save`'s: `DocMdpPermission::allows`, the new `allows_ltv`, and `FieldLock` with `signature_locks`. Façade, WASM (extract and text modules) and SDK: `diffRevisions`, `signatureRevision`, `modifications` with findings. The corpus (35 files in 11 families, including object-stream shadowing and cross-reference rewrites) is built by `tests/attacks.rs`; `fixtures/signed/check_attacks.py` runs in the PR lane's suites job and pins pyHanko 0.38.0's answers. Fuzz target `revision_diff` with seeds, the regression guard and the nightly matrix.

Decisions, proposed and pending the owner ([#894](https://github.com/laudebugs/laminapdf/issues/894), [#895](https://github.com/laudebugs/laminapdf/issues/895)): an `/Info` or XMP update after a signature is `other`, as ADR 0020 §8 reads (pyHanko allows it, and writes one with every signature, so files it makes show their earlier signatures as modified); and the optional render comparison is not built, so a form-field appearance swap that a level allows is `formFill`, as in pyHanko.

Where lamina differs from pyHanko, the corpus says why in each file's note: an unsigned signature field with an appearance, a signature under a level that forbids it, an annotation under level 3 (allowed by the standard, `annotations` here, refused by pyHanko), an object body no section lists and bytes after the last `%%EOF` (pyHanko sees none or cannot read the file).

Not done, left unticked: moving this file to `done/` (E10g, which this depends on, is still `ongoing` with its EU DSS box open, and the board refuses a done todo behind an ongoing one), `/code-review` and CI (not run here), the external security review (plan §8), and checks that need Adobe Acrobat, the EU DSS validator and pdf.js or PDFium: F.09's core column stays `write` because `round-trip` there needs `cargo xtask roundtrip`; F.09 `pdf` is `round-trip` and F.10 `core` and `pdf` are `read`. The LTV rule is one function pair in `laminapdf-save` (`DocMdpPermission::allows_ltv` and the context rules for `/DSS` and document timestamps), not an `is_ltv_only` in `laminapdf-sign`: E10e is not merged, and the planner sits below `laminapdf-sign`, so E10e's planner step calls `allows_ltv`. WASM size budgets were not measured locally.
