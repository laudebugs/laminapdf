# E10f — Certification (DocMDP), field locking (FieldMDP) and allowed changes

| Field | Value |
| --- | --- |
| ID | `E10f` |
| Status | `done` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10d](./E10d-pades-signing-core.md) |
| ADRs | Implements ADR 0020; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e10f-certification-and-locking` |
| PR title | `feat(sign): certification signatures and field locking` |
| Size | M (200–600) |
| PR | [#887](https://github.com/laudebugs/laminapdf/pull/887) |

## Goal

Certify documents (DocMDP transform with P1/P2/P3 on the first signature), lock fields after signing (`/Lock`, FieldMDP transform), and make the planner's violation rules match exactly what each level allows.

## Context

- **Design (Paper):** [G03 Certify and lock](../../design/paper/sign-protect-redact.md#g03-certify-and-lock). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [04 §8.6 Certification vs approval; MDP](../../research/pdf/04-interactive-security.md#86-certification-vs-approval-signatures-mdp)
- [ADR 0007](../../decisions/0007-save-planner.md) §2

## Scope

**In scope**

- Certify option on `Sign`
- Lock dict on signature fields
- Planner rule table tests

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `F.05` certify a document; `F.08` lock fields after signing; `F.09` allowed changes after certification
- **Crates and packages:** `laminapdf-sign`, `laminapdf-save`
- **`Op` variants:** `Sign { certify: Some(P) , lock: .. }`
- **`SaveConstraint`:** signing makes the document `AppendOnly`; adding a signature is allowed without certification and under DocMDP P2/P3, and is a violation under P1 (ADR 0007 §2); signing always runs last in a save (redact → rewrite → sign, ADR 0007 §4); `Sign` is a barrier op (ADR 0006 §5)
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `F.05` → `round-trip` (core, pdf); `F.08` → `round-trip` (core, pdf); `F.09` → `write` (core, pdf) (the planner enforces each level's allowed changes; [E10h](../ongoing/E10h-revision-diff-and-attacks.md) flips it `write` → `round-trip` once existing revisions are checked against them; web and desktop columns flip in [E10j](../ready/E10j-signature-ui.md))

## Tasks

- [x] Transforms: `SignParams::certify` (`DocMdpLevel`) writes a `DocMDP` signature reference and the catalog's `/Perms /DocMDP`; `lock` (`LockSpec`), or a `/Lock` the field holds, writes a `FieldMDP` reference (and the field's `/Lock` when it has none)
- [x] Rules: a certification must be the first signature (`sign-certify-not-first` when applied, `Restriction::CertifyNotFirst` from `would_violate`); the planner's DocMDP table stays `DocMdpPermission::allows`, tested class by class
- [x] Tests (see the Outcome)
- [x] Error code `sign-certify-not-first`, with its `docs/errors` page

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `Sign { certify }`: certification is only allowed as the first signature (a violation on every already-signed fixture); `Sign { lock }` follows E10d
- [ ] Certified outputs show the correct permissions in Adobe Reader (manual) and pyHanko: pyHanko 0.38.0 reads each level and lock back and accepts or refuses a later change as the standard says (in the pull-request lane too); Adobe Reader was not run
- [x] Every op class × P level verdict matches ISO 32000-2 §12.8.2.2 (table test)

## Outcome

- **What it builds.** `Sign` takes two more parameters, `certify` (the new `DocMdpLevel`: `noChanges`, `formFill`, `annotate`, `/P` 1 to 3) and `lock` (E9f's `LockSpec`). `stage` writes them into the signing revision before `/ByteRange`, so no name or string in a transform comes after the placeholders the writer looks for: a `DocMDP` or `FieldMDP` `/Reference` (with `/Data` the catalog, as pyHanko and Acrobat write it) in the signature dictionary, and for a certification the catalog's `/Perms /DocMDP`. A `lock` the field lacks becomes its `/Lock` (through E9f's writer); a `/Lock` the field holds binds without one, and one the library can't read is never overwritten. A lock's `/P` (PDF 2.0) stays in the field's `/Lock`, as pyHanko 0.38.0 keeps it (Table 258 gives the `FieldMDP` parameters no `/P`), and limits an approval signature too; when the signature certifies, the stricter of `certify` and the lock's `/P` is its level. A request whose lock differs from the field's, or seed values (`/SV /MDP`) that ask for a certification, a level or an approval the request doesn't make, are `invalid-op`: a mismatch of levels is refused as pyHanko refuses it, with one message (`InvalidOp` holds a fixed text, so it doesn't print both levels). E9f's check that a file holds no signature before a field is made now judges only the seed values' `/MDP`, so a field with a lock `/P` is created, updated and signed in a signed file. `/Data` of a `FieldMDP` reference is the catalog, so a lock in a file with a direct catalog is refused.
- **First signature only.** Applying a certifying `Sign` to a file that holds any signature (an approval, a certification, a document timestamp, usage rights in `/Perms`) fails with `sign-certify-not-first`. The check is one function (`has_signature`), which also finds a signature dictionary no field and no `/Perms` entry holds in a repaired file, as the planner does. `SavePlanner::would_violate` reports the new `Restriction::CertifyNotFirst` once for each signature, named `certifyNotFirst` in the save plan; the TypeScript `RestrictionKind` of `@laminapdf/ui` gains it. This is the one addition beyond the todo's list: the verdict needs a restriction of its own, since `DocMdp` would say the wrong thing on an approval-signed file.
- **Allowed changes.** The table is `DocMdpPermission::allows` in `laminapdf-save`, as before; the E10 plan put `allowed_changes` in `laminapdf-sign`, which sits above the planner and cannot be called from it, so E10h reaches it from `laminapdf-save`. ADR 0007 §14 and the plan's §4 say so. The table's verdicts are asserted class by class on the fixtures `certified-p1`, `-p2`, `-p3` (`crates/laminapdf/tests/signing.rs`) and on files this PR certified, at each level (round-trip suite case `forms-certified-pN`, which also fills a field as the level allows, saves, reopens, and finds the certification, the lock and the value).
- **Tests.** `crates/laminapdf-sign/tests/certify.rs` (each level read back by the planner, the refusals on nine signed fixtures, each lock action held to its fields, a field's own `/Lock`, certification with a lock, a hostile field name, disagreeing requests, a lock's `/P` on an approval, the stricter level of the request and the lock, seed values that agree or not, a lock `/P` created, updated and signed in a signed file, an unreadable `/Lock`, a shared `/Perms`, a direct catalog, an orphan signature in a repaired file, determinism, an approval after a certification); `fixtures/ops/v1/sign-certify.json` and the serde tests (frozen samples unchanged, bad levels refused); `packages/sdk/test/signing.test.ts`. `fixtures/signed/check_signed.py` runs in the pull-request lane (`suites`): pyHanko 0.38.0 reads back each `DocMDP` level and `FieldMDP` lock, and a field fill or a rotation appended after the signature is accepted or refused as the level and the lock say, while `pdfsig` and `qpdf --check` read the files; I ran it locally (11 files, none failing).
- **Capability rows.** F.05 and F.08 `round-trip` (core, pdf) and F.09 `write` (core, pdf), as the todo asks; web and desktop flip in E10j, and E10h flips F.09 to `round-trip`.
- **Not exercised.** Adobe Reader, the EU DSS validator, pdf.js and PDFium on the certified files (the full lane's `cargo xtask roundtrip` opens the round-trip suite's files in the last two). pyHanko 0.38.0 refuses a new annotation after a certification at P3 (its diff analysis has no rule for it), so the P3 annotation allowance is asserted from the standard and Lamina's planner, not by pyHanko; the guide says so. The Adobe Reader and pyHanko acceptance box stays unticked: pyHanko is done, Adobe was not run.
- **Limits.** P2's "instantiating page templates" is not modelled: the planner refuses every page change at each level, which is safe. The class a certifying `Sign` has stays `Signature` (or `Document` for a visible new field, as E10d), so P1 refuses it on `DocMdp` too.

## Post-merge checks

None.

## Tests

- Rule table tests

## Docs to update

- User help: certifying
- [full-editor §E10](../../plans/full-editor.md#e10-signatures) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
