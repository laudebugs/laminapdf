# E12n — Save a redaction: scan the bytes, rewrite without history, fresh /ID[0]

| Field | Value |
| --- | --- |
| ID | `E12n` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E10d](../done/E10d-pades-signing-core.md), [E12i](./E12i-verify-and-report.md) |
| ADRs | Follows [0007](../../decisions/0007-save-planner.md) (§5 with its redaction exception), [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0026](../../decisions/0026-error-and-diagnostic-contract.md) |
| Branch | `feat/e12n-save-scan-and-rewrite` |
| PR title | `feat(save): scan redacted saves, rewrite without history, fresh /ID[0]` |
| Size | L (400–800) |
| PR | — |

## Goal

Make the save the last line of defence: a save that includes an applied redaction recomputes a stale report, writes the full rewrite to a buffer, scans the bytes it wrote, and commits to the sink only if nothing leaks; the rewrite keeps no earlier revision and gets a fresh `/ID[0]`; a pending `Sign` follows on top.

## Context

- [E12 feature plan §5](../../plans/editor/e12-redaction.md#5-the-verification-report-and-the-leak-gate-e12i-e12j) (stale reports, the save-time scan, what it reads and skips, acknowledgements) and [§6](../../plans/editor/e12-redaction.md#6-saving-and-the-save-constraint) (the save table, `/ID[0]`)
- [#967](https://github.com/laudebugs/laminapdf/issues/967): the owner decided on 2026-12-03 that a save applying a redaction writes a fresh random `/ID[0]`, a stated exception to [ADR 0007](../../decisions/0007-save-planner.md#5-writers) §5; mind #901 and #958 for R2–R4 files
- [UI/UX plan §5.7](../../plans/ui-ux.md#57-trust-surfaces-r9r13) and [product research](../../research/product/pdf-app-product-and-ux.md#three-differentiators-ranked): **saving is blocked** while the report shows any leak
- [ADR 0007](../../decisions/0007-save-planner.md) §4 (redact → full rewrite → sign; the readable buffer before signing); [E10d](../done/E10d-pades-signing-core.md) provides `Sign` for the redact-then-sign test

## Scope

**In scope**

- A save (and `save_copy`) with a stale report runs `verify_redactions` on the current state first and decides on that result
- `RewriteReason::Redaction`; the full rewrite writes only what the trailer reaches, object streams fresh, no free-list entries
- The buffered save: the rewrite goes to a readable buffer (the desktop may use a temporary file, whose bytes are already redacted; the web fails with `limit-exceeded` before writing when WebAssembly memory can't hold it), then the byte scan and hard checks run over it, then it is committed; with a pending `Sign`, the scan runs on the rewrite before signing
- The byte scan: strings, names with `#xx` decoded, and text-bearing streams, with plan §4's matching rule; content streams and the accepted visible copies left to the verify rows; font programs, image data and ICC profiles skipped
- `redaction-leak` (no override); `SaveOptions` acknowledgement of warning rows by row
- A fresh random `/ID[0]` from the entropy seed; `/U` computed again for an R2–R4 file
- Fixtures: `history.pdf`, `objstm.pdf`, `encrypted.pdf`, `encrypted-r4.pdf` (plan §10)

**Out of scope** (and which todo covers it)

- Ungating and the SDK: [E12o](E12o-ungate-and-sdk.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-save`, `laminapdf-ops`
- **`Op` variants:** none new
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** the buffer's home differs (memory on the web, memory or a temporary file on the desktop)
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Stale-report recomputation
- [ ] Buffered save and byte scan
- [ ] `redaction-leak` and acknowledgements
- [ ] Rewrite reason and fresh `/ID[0]`
- [ ] Redact-then-sign test
- [ ] From E12c: a property test that applying then undoing redactions saves byte-identical output and redo the same bytes as the first apply (E12c checks the overlay snapshot only)

## Acceptance criteria

- [ ] No previous revision survives (single revision, no free-list remnants, no unreachable object, no object stream holding a removed object) on `history.pdf` and `objstm.pdf`; `encrypted.pdf` and `encrypted-r4.pdf` stay encrypted and open with their passwords
- [ ] `/ID[0]` differs from the source's; `width-a.pdf` and `width-b.pdf` with one fixed seed save to identical files
- [ ] An attachment leak makes `save` and `save_copy` fail with `redaction-leak`; after `DeleteAttachment` alone, the next save recomputes the stale report and succeeds; a leak injected after the report is caught by the byte scan and nothing reaches the sink
- [ ] A visible unmarked copy the report lists doesn't fail the scan; the same term in an Info entry does
- [ ] T2b's `laminapdf check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` on any redacted fixture
- [ ] Redact then sign in one save (moved here from E10d): with pending `ApplyRedactions` and a pending `Sign` (E10d software signer), the planner writes the full rewrite first, scans it, and adds the signature as an incremental revision on top (ADR 0007 §4); the output has exactly two revisions, the signature validates in pyHanko, and no redacted content is in either revision

## Post-merge checks

None.

## Tests

- Unit per case above; the redact-then-sign test; a test greps errors and logs for the fixtures' markers

## Docs to update

- `redaction-leak`: an entry in `fixtures/codes.json` and a `docs/errors/` page
- [ADR 0007](../../decisions/0007-save-planner.md) §5: say the redaction `/ID[0]` exception is built
- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §5 and §6
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- Buffering holds the whole output; very large files on the web hit `limit-exceeded`, which the apply dialog's `Limits` check tries to prevent

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
