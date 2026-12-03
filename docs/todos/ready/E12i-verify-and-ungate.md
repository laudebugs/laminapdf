# E12i — Verify redactions, rewrite without history, and make the op public

| Field | Value |
| --- | --- |
| ID | `E12i` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E10d](../done/E10d-pades-signing-core.md), [E12d](./E12d-scrub-annotations-fields-actions.md), [E12h](./E12h-paths-shadings-patterns.md), [E12k](./E12k-image-pixels.md), [E12l](./E12l-scrub-metadata-attachments.md), [E12m](./E12m-fonts-and-tags.md) |
| ADRs | Amends [0007](../../decisions/0007-save-planner.md) §5 if [#967](https://github.com/laudebugs/laminapdf/issues/967) is accepted; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0026](../../decisions/0026-error-and-diagnostic-contract.md) |
| Branch | `feat/e12i-verify-and-ungate` |
| PR title | `feat(redact): verification report, full rewrite and public ApplyRedactions` |
| Size | L (400–800) |
| PR | — |

## Goal

Complete `ApplyRedactions`: the op checks its own result (`verify_redactions`) and rolls back on any hard failure; the report lives in the overlay; every save that includes a redaction writes to a buffer, scans the bytes it wrote and refuses while anything leaks; the rewrite drops every earlier revision and gives the file a fresh `/ID[0]`; and the `cfg` gate goes, so the op joins `laminapdf`, `@laminapdf/sdk` and the JSON schema. G.06 flips to `round-trip` for core and `pdf`.

## Context

- [E12 feature plan §5](../../plans/editor/e12-redaction.md#5-the-verification-report-and-the-leak-gate-e12i-e12j) (the rows, hard failures, leaks, acknowledgements, the save-time scan, the report's rules) and [§6](../../plans/editor/e12-redaction.md#6-saving-and-the-save-constraint) (the save table, `/ID[0]`)
- [#967](https://github.com/laudebugs/laminapdf/issues/967): a fresh `/ID[0]` on a redaction save; proposed, pending owner decision. Build it (the plan's safe option) unless the owner has decided otherwise by the time this starts; mind #901 and #958 for R2–R4 files
- [UI/UX plan §5.7](../../plans/ui-ux.md#57-trust-surfaces-r9r13) and [product research](../../research/product/pdf-app-product-and-ux.md#three-differentiators-ranked): **saving is blocked** while the report shows any leak
- [ADR 0007](../../decisions/0007-save-planner.md) §4 (redact → full rewrite → sign; the readable buffer before signing); [E10d](../done/E10d-pades-signing-core.md) provides `Sign` for the redact-then-sign test
- E11d's in-op scan (`sanitise-incomplete`) is the model for `redaction-incomplete`

## Scope

**In scope**

- `verify_redactions(doc, &AppliedRedactions) -> RedactionReport`, run inside the op and on demand; every row of plan §5, "Unmarked copies" included; the page-text row reads every reachable content-like stream (forms drawn or not, `/Stm` references, soft-mask groups, patterns, Type 3 procedures, appearances)
- The report in the overlay: undo clears it, fix ops make it stale, the SDK and CLI see it
- The byte scan over text-bearing objects only (strings, XMP, scripts, attachments' text, content through extraction), skipping font programs, image data and ICC profiles
- The save: a save (and `save_copy`) that includes an applied redaction writes to a readable buffer, runs the byte scan and the hard checks over the bytes written, and commits to the sink only if they pass; otherwise `redaction-leak`
- `SaveOptions` acknowledgement of warning rows (fonts that couldn't be cut)
- The report's JSON (`laminapdf.redaction/1`): terms as ordinals with counts, never text, hashes or lengths
- `redaction-incomplete`, `redaction-leak`, `redaction-mark-missing`: entries in `fixtures/codes.json` and `docs/errors/` pages
- `RewriteReason::Redaction`; the full rewrite writes only what the trailer reaches, object streams fresh, no free-list entries; a fresh `/ID[0]` from the entropy seed, with `/U` and `/O` computed again for an R2–R4 file
- Remove the `cfg` gate: `ApplyRedactions` joins the default `Op` enum, `laminapdf`, `@laminapdf/sdk`, the JSON schema; drop the CI step's flag; freeze the first `fixtures/ops/v1/` sample; `redaction_marks`, `redaction_selection` and `verify_redactions` in the SDK
- Fixtures: `history.pdf`, `objstm.pdf`, `encrypted.pdf`, `encrypted-r4.pdf` (plan §10)

**Out of scope** (and which todo covers it)

- The apply dialog, the report panel and the render check: [E12j](E12j-apply-dialog-and-report.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction
- **Crates and packages:** `laminapdf-ops`, `laminapdf-save`, `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk`
- **`Op` variants:** `ApplyRedactions` (completed)
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `G.06` → `round-trip` for core and `pdf`; web and desktop flip in [E12j](E12j-apply-dialog-and-report.md)

## Tasks

- [ ] Checker and report, in the overlay
- [ ] Error codes
- [ ] Planner: rewrite reason, buffered save-time scan, acknowledgements, fresh `/ID[0]`
- [ ] Remove the gate; SDK surface, example, `fixtures/ops/v1/` sample
- [ ] Redact-then-sign test

## Acceptance criteria

- [ ] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [ ] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock, usage rights) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `ApplyRedactions` (`Document`, barrier, `requires_rewrite`): `RequiresRewrite` on unsigned files and `Conflict` on every signed fixture
- [ ] No previous revision survives (single revision, no free-list remnants, no unreachable object, no object stream holding a removed object) on `history.pdf` and `objstm.pdf`; `encrypted.pdf` and `encrypted-r4.pdf` stay encrypted and open with their passwords
- [ ] `/ID[0]` differs from the source's; `width-a.pdf` and `width-b.pdf` with one fixed seed save to identical files
- [ ] A deliberately broken scrubber makes the op fail with `redaction-incomplete` and nothing changes; an attachment leak makes `save` and `save_copy` fail with `redaction-leak` until it is removed; a leak injected after the report (a stale report) is caught by the save-time scan and nothing reaches the sink; undo of the apply clears the report
- [ ] The exported report and every error and log line hold no fixture secret marker, no hash of one and no term length
- [ ] T2b's `laminapdf check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` on any redacted fixture
- [ ] Redact then sign in one save (moved here from E10d): with pending `ApplyRedactions` and a pending `Sign` (E10d software signer), the planner writes the full rewrite first and the signature as an incremental revision on top (ADR 0007 §4); the output has exactly two revisions, the signature validates in pyHanko, and no redacted content is in either revision
- [ ] The published artefacts were checked while the gate stood: from here on, the packaged crates' rustdoc JSON and the SDK `.d.ts` list `ApplyRedactions` only because this PR adds it

## Post-merge checks

None.

## Tests

- Unit per report row; golden `RedactionReport` JSON per fixture; the redact-then-sign test
- The `redact` fuzz target's oracle becomes the full `verify_redactions` plus a marker scan

## Docs to update

- User help: redaction in the library guide
- `docs/agents/api-reading-and-editing.md` and `api-bindings.md`: the op and the functions; `commands.md`: the `cfg` step removed
- [ADR 0007](../../decisions/0007-save-planner.md) §5: the `/ID[0]` exception, once #967 is decided
- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §5
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- The scans cost a pass over every object; they share E11d's work budget, and running out fails the op or the save (fail closed)
- Buffering the save holds the whole output in memory; for very large files on the web this joins the `Limits` the apply dialog already checks

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
