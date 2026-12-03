# E12i — Verify redactions, rewrite without history, and make the op public

| Field | Value |
| --- | --- |
| ID | `E12i` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E10d](../done/E10d-pades-signing-core.md), [E12d](./E12d-scrub-and-rewrite.md), [E12g](./E12g-paths-images-shadings.md), [E12h](./E12h-fonts-and-tags.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0026](../../decisions/0026-error-and-diagnostic-contract.md) |
| Branch | `feat/e12i-verify-and-ungate` |
| PR title | `feat(redact): verification report, full rewrite and public ApplyRedactions` |
| Size | L (400–800) |
| PR | — |

## Goal

Complete `ApplyRedactions`: the op checks its own result (`verify_redactions`) and rolls back on any hard failure, the save planner forces a full rewrite with no earlier revision and refuses to save while the report holds a leak, and the `unstable-redaction` gate goes, so the op joins `laminapdf`, `@laminapdf/sdk` and the JSON schema. G.06 flips to `round-trip` for core and `pdf`.

## Context

- [E12 feature plan §5](../../plans/editor/e12-redaction.md#5-the-verification-report-and-the-leak-gate-e12i-e12j) (the rows, hard failures and leaks, the byte scan, the report schema) and [§6](../../plans/editor/e12-redaction.md#6-saving-and-the-save-constraint) (the save table)
- [UI/UX plan §5.7](../../plans/ui-ux.md#57-trust-surfaces-r9r13) and [product research](../../research/product/pdf-app-product-and-ux.md#three-differentiators-ranked): the verification report is the product's proof; **saving is blocked** while the report shows any leak
- [ADR 0007](../../decisions/0007-save-planner.md) §4 order (redact → full rewrite → sign); [E10d](../done/E10d-pades-signing-core.md) provides `Sign` for the redact-then-sign test
- E11d's in-op scan (`sanitise-incomplete`) is the model for `redaction-incomplete`

## Scope

**In scope**

- `verify_redactions(doc, &AppliedRedactions) -> RedactionReport`, run inside the op and on demand; JSON schema `laminapdf.redaction/1`, terms as SHA-256 hashes, no document text
- The byte scan of every string and decoded non-content stream the writer will write, in each encoding plan §4 names
- `redaction-incomplete` (hard failure, rollback), `redaction-leak` (save refused, no override), `redaction-mark-missing`: entries in `fixtures/codes.json` and `docs/errors/` pages
- `RewriteReason::Redaction`; the full rewrite writes only what the trailer reaches, object streams fresh, no free-list entries
- Remove E12c's `unstable-redaction` gate: `ApplyRedactions` joins the default `Op` enum, `laminapdf`, `@laminapdf/sdk`, the JSON schema; freeze its first `fixtures/ops/v1/` sample here; `redaction_marks` and `verify_redactions` in the SDK
- Fixtures: `history.pdf`, `objstm.pdf`, `encrypted.pdf` (plan §9)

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

- [ ] Checker and report
- [ ] Error codes
- [ ] Planner: rewrite reason, leak refusal
- [ ] Remove the gate; SDK surface, example, `fixtures/ops/v1/` sample
- [ ] Redact-then-sign test

## Acceptance criteria

- [ ] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [ ] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock, usage rights) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `ApplyRedactions` (`Document`, barrier, `requires_rewrite`): `RequiresRewrite` on unsigned files and `Conflict` on every signed fixture
- [ ] No previous revision survives (single revision, no free-list remnants, no unreachable object, no object stream holding a removed object) on `history.pdf` and `objstm.pdf`; `encrypted.pdf` stays encrypted
- [ ] A report is generated for every apply; a deliberately broken scrubber makes the op fail with `redaction-incomplete` and nothing changes; an attachment leak makes every save fail with `redaction-leak` until it is removed
- [ ] T2b's `laminapdf check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` on any redacted fixture
- [ ] Redact then sign in one save (moved here from E10d): with pending `ApplyRedactions` and a pending `Sign` (E10d software signer), the planner writes the full rewrite first and the signature as an incremental revision on top (ADR 0007 §4); the output has exactly two revisions, the signature validates in pyHanko, and no redacted content is in either revision

## Post-merge checks

None.

## Tests

- Unit per report row; golden `RedactionReport` JSON per fixture; the redact-then-sign test
- A test greps errors, logs and the exported report for the fixtures' secret markers

## Docs to update

- User help: redaction in the library guide
- `docs/agents/api-reading-and-editing.md` and `api-bindings.md`: the op and the functions
- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §5
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- The byte scan costs a pass over every object; it shares E11d's work budget, and running out fails the op (fail closed)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
