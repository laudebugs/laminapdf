# E10d — PAdES B-B signing core with two-phase external signing

| Field | Value |
| --- | --- |
| ID | `E10d` |
| Status | `done` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E9f](./E9f-signature-fields.md), [E10b](./E10b-signatures-feature-plan.md) |
| ADRs | Implements ADR 0020; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e10d-pades-signing-core` |
| PR title | `feat(sign): PAdES B-B signing with prepare/inject API` |
| Size | L (600–1,500) |
| PR | [#884](https://github.com/laudebugs/laminapdf/pull/884) |

## Goal

Create `laminapdf-sign`: signature dictionary with `/ByteRange` and fixed-size `/Contents` placeholder (size estimation + retry), CMS SignedData detached (`ETSI.CAdES.detached`, SHA-256, `signing-certificate-v2`), visible or invisible widget, executed by the save planner as its last step; public two-phase API `prepare() → digest`, external sign, `inject(cms)`.

## Context

- ADR 0020
- [ADR 0007](../../decisions/0007-save-planner.md) §4
- [04 §8.2 ByteRange/Contents](../../research/pdf/04-interactive-security.md#82-the-byterange--contents-mechanism)
- [04 §8.5 PAdES baseline](../../research/pdf/04-interactive-security.md#85-pades-baseline-levels-etsi-en-319-142-1-current-v121-2024-01)
- ETSI EN 319 142-1, RFC 5652

## Scope

**In scope**

- `Sign` op (records request; barrier)
- Planner integration (signing revision assembled in memory; digest streamed)
- `Signer` trait and a software signer (PKCS#8 key). The trait is **two-phase** ([shareable-libraries §8](../../plans/shareable-libraries.md#8-changes-to-existing-todos)): `prepare` returns the digest to sign, `finish` takes the signature (converting WebCrypto's P1363 ECDSA output to DER), so WebCrypto, the Secure Enclave and HSMs, which are async or remote, fit a synchronous core ([report: signing](../../research/libraries/shareable-libraries.md#signing-prepare-hand-off-the-digest-finish))
- Two-phase API in `lamina` and `@laminapdf/sdk`

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `F.03` certificate-based digital signatures; `F.11` signing workflows via external services
- **Crates and packages:** new `laminapdf-sign` (core), `laminapdf-save`
- **`Op` variants:** `Sign` (class `Signature`, barrier)
- **`SaveConstraint`:** signing makes the document `AppendOnly`; adding a signature is allowed without certification and under DocMDP P2/P3, and is a violation under P1 (ADR 0007 §2); signing always runs last in a save (redact → rewrite → sign, ADR 0007 §4); `Sign` is a barrier op (ADR 0006 §5)
- **Web vs desktop:** identical in core; key sources in E10i
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `F.03` → `write` (core, pdf); `F.11` → `write` (core, pdf)

## Tasks

- [x] Crate and deps (deny-checked): `laminapdf-sign` builds its DER by hand over `sha2`; the software signer (`software-signer`, off in WebAssembly) adds `p256`, `p384` and `signature`. `rsa` is not a dependency yet, so RUSTSEC-2023-0071 is not in `deny.toml` (ADR 0020, amendment 2026-11-30); E10i adds both
- [x] Placeholder and estimation: `/Contents` sized from the certificates and the key (1 KiB rounds), `SignParams::reserve` to override, `sign-placeholder-too-small` with the size to retry with
- [x] CMS builder: content type, message digest and `signing-certificate-v2` (PAdES), or a signing time (`adbe.pkcs7.detached`); SHA-256, SHA-384, SHA-512; ECDSA P-256 and P-384 (signed and validated), RSA certificates read and the value's length checked (no RSA signature is made or validated here)
- [x] Planner step: the pending `Sign` is among the pending changes the planner judges; a repaired base is rewritten first, then the signature goes on top as an incremental revision
- [x] Two-phase API: `prepare_signature`, `finish_signature`, `adopt_signature`, `Signer`, `sign_document`, `SoftwareSigner`; `Document::prepare_signature`, `finish_signature` and `sign` in the façade; `prepareSignature` and `finishSignature` in the WebAssembly bindings and the SDK
- [x] Tests (see the Outcome)
- [x] `Sign` with `SignTarget` and `SignParams` as in the [E10 plan §2.2](../../plans/editor/e10-signatures.md#22-the-signing-op-f03-f05-f06-f08), without `appearance`, `certify` and `lock` (a visible signature is the new field's box; `certify` and `lock` are E10f's); `prepare_signature` and `finish_signature` ([§2.4](../../plans/editor/e10-signatures.md#24-the-two-phase-api-f11))
- [x] Error codes `sign-field-signed`, `sign-placeholder-too-small` and `sign-key-unsupported`, with their `docs/errors` pages

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `Sign`: allowed with no certification, on P2 and P3 and on the FieldMDP-lock fixture; violation on P1
- [ ] Signed output validates in pyHanko, `pdfsig` (external), Adobe Reader (manual, recorded) and EU DSS validation (B-B): pyHanko 0.38.0, `pdfsig` and `qpdf --check` pass (below), in the pull-request lane too; Adobe Reader and EU DSS were not run
- [x] Signing on a base with a pending rewrite reason that exists already (a repaired base, ADR 0007 §2) produces the full rewrite then the signature as an incremental revision in one save (ADR 0007 §4); the same ordering with a pending redaction is tested in [E12n](../ready/E12n-save-scan-and-rewrite.md), once `ApplyRedactions` exists
- [x] Byte layout satisfies the SWA defences (a=0, exact gap, hex-only)

## Outcome

- **What it builds.** `laminapdf-sign` (core): `prepare_signature` plans the save like `Save` does (a repaired base is rewritten first; a P1 certification or a field lock that forbids the signature refuses it), stages the signature dictionary in a System transaction, writes the revision with `IncrementalWriter`, writes `/ByteRange` over its ten-digit placeholder, hashes the two ranges and returns the DER of the signed attributes. `finish_signature` builds the CMS (content type, message digest, `signing-certificate-v2` for `ETSI.CAdES.detached`; a signing time for `adbe.pkcs7.detached`, a `GeneralizedTime` outside 1950 to 2049;

  SHA-256, SHA-384, SHA-512) and injects it as hex. It checks the signer's answer: ECDSA as strict DER or raw `r ‖ s`, each in range, DER tried first; RSA as long as the modulus. `finish_and_adopt` refuses a document that changed since `prepare_signature`, or another one, with `sign-document-changed`; a prepared signature is tied to its document and state by `Document::state_token`, so an edit, a save, an undo or a redo between the calls is refused (a call that changes nothing is not) and the document keeps its edit and its request.

  `Signer`, `sign_document` and `SoftwareSigner` (ECDSA keys from PKCS#8, feature `software-signer`) are the one-call form. The `Sign` op records the request outside the overlay, as `SetEncryption` does, and is a barrier; a plain save leaves it pending. `reserve` is at most 1 MiB, and the level, left out, follows the sub-filter (`bb` for `ETSI.CAdES.detached`, `none` for `adbe.pkcs7.detached`, which is not PAdES; a level that doesn't go with it is refused).
- **Placement was a proposal, now decided by the owner ([#885](https://github.com/laudebugs/laminapdf/issues/885)).** Putting `sign` and the two calls in every WebAssembly module (ADR 0016's sign row), writing the DER by hand instead of `cms`, `x509-cert` and `der`, and the stricter class for a visible new field were proposals; the owner confirmed them, and ADR 0016 and the ADR 0020 amendment say so. The stricter rule stays.
- **Deviations from the todo.** `rsa` is not a dependency, so RUSTSEC-2023-0071 is not in `deny.toml`. The signature dictionary lives in `laminapdf-ops`, since `laminapdf-sign` sits above `laminapdf-save`. `SignAppearance`, `certify` and `lock` of E10 plan §2.2 are not in the op: a visible signature is the new field's box, and the other two are E10f's. Dependencies added: `p256`, `p384` and `signature` (optional, `software-signer`); `test-support` turns on their `getrandom` features and generates test keys with the curve crates' own generator.
- **Class.** `Sign` is class `Signature`, except a visible new field or one under another field, which is `Document` like `CreateField` (pyHanko refuses a new visible field after a certification). Verdicts are asserted in `crates/laminapdf/tests/signing.rs` on `approval.pdf`, `two-signatures.pdf`, `certified-p1`, `-p2`, `-p3`, `locked.pdf`, `form-locked-include.pdf`, `form-locked-exclude.pdf`, `form-certified-p2.pdf` and `signature-field-locked.pdf`: allowed, except P1 (`DocMdp`) and a new field under a lock on every field or under an exclude lock (`FieldMdp`).
- **Validation.** `fixtures/signed/check_signed.py` runs pyHanko 0.38.0, `pdfsig` and `qpdf --check` on every file `crates/laminapdf-sign/tests/sign.rs` signs when `LAMINA_SIGNED_OUT` is set, and fails when a tool is missing. The full lane's `suites` job runs it on every pull request, and the nightly's `signed-saves` job too; I ran it locally (15 files, none failing).

  The files cover PAdES B-B attributes, SHA-256, SHA-384 and SHA-512, P-256 and P-384, a visible and an invisible field, two signatures, a signature after `certified-p2` and `-p3`, a repaired base rewritten then signed, a base with cross-reference and object streams, the two-phase and retry flows, and the Adobe sub-filter. Not run: Adobe Reader, EU DSS, pdf.js, PDFium (the round-trip suite's signed case only reopens the file in Lamina PDF; the full lane's `cargo xtask roundtrip` opens it in the others).
- **Tests.** Unit: the DER writer and reader, UTC conversion and the `GeneralizedTime` boundaries, strict ECDSA values and every rejection, the error codes.

  `tests/sign.rs`: byte layout, the message digest, determinism with a fixed key and time, the two-phase flow with WebCrypto's raw signature equal to the one-shot file, placeholder too small and the retry, bad values, junk certificates, an edit after prepare and another document refused, a hostile reserve, a level that does not go with the sub-filter, an encrypted document, a decoy of the placeholders in the same revision, certification levels, a redacted `Debug`. `tests/regressions.rs` and the `sign_cert` fuzz target.

  The SDK's `signing.test.ts` signs with a non-extractable WebCrypto key. Test keys are generated in memory by the curve crates and never written; the certificates in the seeds are public.
- **Not exercised.** RSA: no key is made (the `rsa` crate is not a dependency), so a test reads an RSA certificate and checks the length of the value against its modulus, and the CMS built with an unverified value is not validated by any tool. Signing an encrypted document is refused, as a test shows, until E11b.
- **Limits.** Undoing a `Sign` that made its field takes the request with it, and redoing brings back the field but not the request: signing then fails with `invalid-op` until the op is applied again (documented on `Sign` and in the E10 plan §2.2, tested). The CMS size is estimated from the chain and the key (1 KiB rounds), and `sign-placeholder-too-small` carries the size to retry with. The WebAssembly budgets are raised from CI's numbers (ADR 0016 §6).

## Post-merge checks

None.

## Tests

- Validation by external tools in CI
- Determinism with a fixed key and time

## Docs to update

- API docs: signing
- [full-editor §E10](../../plans/full-editor.md#e10-signatures) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
