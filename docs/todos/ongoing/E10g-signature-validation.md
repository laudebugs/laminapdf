# E10g — Signature validation: integrity, chain, revocation, signer inspection

| Field | Value |
| --- | --- |
| ID | `E10g` |
| Status | `ongoing` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10d](../done/E10d-pades-signing-core.md) |
| ADRs | Implements ADR 0020; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e10g-signature-validation` |
| PR title | `feat(sign): signature validation with structured results` |
| Size | L (600–1,500) |
| PR | [#888](https://github.com/laudebugs/laminapdf/pull/888) |

## Goal

Validate each signature per the 04 §8.8 checklist: structural rules (ByteRange shape, hex-only Contents, exact gap, c+d at a revision end), digest and CMS signature, `signing-certificate-v2`, chain building to trust anchors at signing time, timestamps, revocation (OCSP/CRL from CMS/DSS or fetched at the edge where reachable); a structured result (intact/valid/trusted/coverage/modification level) and signer/certificate inspection.

## Context

- **Design (Paper):** [G04 Signature validation](../../design/paper/sign-protect-redact.md#g04-signature-validation). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [04 §8.8 Attacks on signatures](../../research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research)
- ADR 0020

## Scope

**In scope**

- Validator in `laminapdf-sign`
- Revocation fetcher interface (edge)
- OCSP and CRL response parsers and the DSS writer ([ADR 0020 §2](../../decisions/0020-signatures-and-crypto-backends.md#2-formats-and-levels))
- A fuzz target for the CMS and signature-dictionary parsers
- Measure the bundled EU trusted-list snapshot and record its size
- Certificate viewer data API

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `F.04` verify signatures; `F.07` inspect signer identity and certificates
- **Crates and packages:** `laminapdf-sign`
- **`SaveConstraint`:** read-only
- **Web vs desktop:** desktop uses OS trust store; web uses the trust list decided in E10b
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `F.04` → `read` (core, pdf); `F.07` → `read` (core, pdf) (web and desktop columns flip in [E10j](../ready/E10j-signature-ui.md), with the signature panel)

## Tasks

- [x] Structural checks
- [x] CMS verify
- [x] Chain and time
- [ ] Revocation (OCSP and CRL parsers, DSS writer): the readers, the use of a file's `/DSS` and tests are done; the DSS writer moved to [E10k](../ready/E10k-validation-edges-dss-and-trust-list.md)
- [x] Result model
- [x] Fuzz target for the CMS and signature-dictionary parsers
- [ ] Size of the bundled EU trusted-list snapshot recorded: moved to [E10k](../ready/E10k-validation-edges-dss-and-trust-list.md), which bundles it
- [x] `validate_signatures` and `signature_signer` in `laminapdf` and `@laminapdf/sdk` ([E10 plan §2.3](../../plans/editor/e10-signatures.md#23-reading-and-checking-f04-f07-f10)); until E10h, `modifications` is `NotChecked`
- [x] The `trustStore` `Platform` flag and its row in ADR 0010's table
- [x] Error codes `signature-malformed` and `signature-algorithm-unsupported`, with their `docs/errors` pages

## Acceptance criteria

- [ ] Validation verdicts match EU DSS on a fixture set of valid/invalid/expired/revoked signatures
- [x] Any structural anomaly is a hard failure (USF tests)

## Outcome

Built: the validator in `laminapdf-sign` (structure rules, bounded CMS, X.509, OCSP, CRL and timestamp readers, chain building, time as an input, trust never assumed), the result model, `signature_signer`, the façade, WASM (extract and text modules) and SDK calls, the `signature_parse` fuzz target with seeds and the regression guard, `fixtures/signed/check_validation.py` (verdicts against pyHanko on the fixtures and their variants, in the PR lane), the `trustStore` flag, two error codes.

Choices, proposed and pending the owner's decision ([#889](https://github.com/laudebugs/laminapdf/issues/889)): the curves and RSA stay out of WebAssembly. Checking a signature value is a `SignatureVerifier` the caller gives; the browser lists the checks (`signatureChecks`), verifies them with WebCrypto (`verifySignatureChecks`) and replays the answers. Native callers use `SoftwareVerifier` (feature `software-verifier`: `rsa` 0.10 for verification only, `ed25519-dalek`). See the ADR 0020 amendment.

Not done, left unticked:

- **DSS writer**, the **revocation fetcher**, the **trusted-list snapshot** and the recorded revocation fixtures moved to [E10k](../ready/E10k-validation-edges-dss-and-trust-list.md); the readers and the use of a file's `/DSS` are done.
- **EU DSS** verdicts: the validator was not run. The agreement checked is with pyHanko only, so that acceptance box stays unticked. Revoked and expired are covered by Rust tests with generated data, not by DSS.
- The "structural anomalies" box is ticked on the structure unit tests and the pyHanko variants; the published attack files are E10h's corpus.
- Adobe, pdf.js and PDFium were not run.
- Not claimed: no signed file tests RSA-PSS, so a signature that uses it is reported unsupported; Ed25519 is tested at the verifier only and left unchecked in the browser; SHA-1 and 1024-bit RSA are warned about but untested end to end; `adbe.pkcs7.sha1` and `adbe.x509.rsa_sha1` are reported unsupported, not deprecated-and-checked.

Note for merging with #887: `check_validation.py` reads every file in `fixtures/signed/`, and the field-lock files are E10f's. If #887's stale `invoice-lock-p-second.pdf` can disagree, merge `main` once #887 lands and run the script again.

Divergences from pyHanko, by design: bytes after the CMS in `/Contents` must be zeros (pyHanko ignores them), and a document timestamp's authority is judged when it stamped.

## Post-merge checks

None.

## Tests

- Fixture set with expected verdicts

## Docs to update

- API docs: validation
- [full-editor §E10](../../plans/full-editor.md#e10-signatures) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
