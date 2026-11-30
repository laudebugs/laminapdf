# E10k — Validation edges: the DSS writer, the revocation fetcher and the trusted-list snapshot

| Field | Value |
| --- | --- |
| ID | `E10k` |
| Status | `ready` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10g](../ongoing/E10g-signature-validation.md) |
| ADRs | Implements ADR 0020 §5, §9; Follows [0010](../../decisions/0010-platform-adapter.md) |
| Branch | `feat/e10k-validation-edges` |
| PR title | `feat(sign): DSS writer, revocation fetcher interface and trusted-list snapshot` |
| Size | M (200–600) |
| PR | — |

## Goal

Finish the parts of validation that [E10g](../ongoing/E10g-signature-validation.md) left out: write a `/DSS` into a signed file, give the edge an interface to fetch OCSP responses and CRLs, and bundle a snapshot of the EU Trusted Lists with its size recorded.

## Context

- [E10 plan §7](../../plans/editor/e10-signatures.md#7-todos): E10g's OCSP and CRL readers and its use of a file's own `/DSS` are done; this todo holds what moved out of it.
- ADR 0020 §9: the snapshot is refreshed by a task at each release.

## Scope

**In scope**

- The DSS writer: an incremental revision that adds `/DSS` `/Certs`, `/OCSPs` and `/CRLs` (and `/VRI`), allowed at every DocMDP level through the planner's rule (`DocMdpPermission::allows_ltv`, with the revision judge of E10h's `revdiff` to tell a revision of validation data alone)
- The revocation fetcher interface at the edge (desktop engine, the web app, the CLI): `CertificateInfo`'s OCSP and CRL URLs in, `RevocationData` out, never fetched by the core
- The bundled EU Trusted Lists snapshot: its source URL, date and hash in `fixtures/signed/trust/`, a refresh task, and its size recorded
- Recorded OCSP and CRL responses for the test CA in `fixtures/signed/revocation/` (good, revoked, unknown), so no test reaches the network

**Out of scope** (and which todo covers it)

- B-LT and B-LTA signing flows: a later round, by the owner's decision ([E10 plan §10](../../plans/editor/e10-signatures.md#10-decisions-on-the-open-questions) item 8)
- The certificate viewer and trust UI: [E10j](E10j-signature-ui.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): none new
- **Crates and packages:** `laminapdf-sign`, `laminapdf`, `@laminapdf/sdk`
- **`SaveConstraint`:** a DSS revision is allowed at every DocMDP level
- **Web vs desktop:** the web trusts the bundled snapshot and the user's anchors; the desktop adds the OS store ([E10i](E10i-platform-signers.md))
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] DSS writer
- [ ] Revocation fetcher interface
- [ ] EU Trusted Lists snapshot, its refresh task and its recorded size
- [ ] Recorded OCSP and CRL fixtures

## Acceptance criteria

- [ ] A file with a DSS written here validates with its revocation data and no option
- [ ] The snapshot's size is recorded in the ADR 0016 budget table or ADR 0020 §9

## Post-merge checks

None.

## Tests

- A DSS round trip: written, reopened, read by validation and by pyHanko

## Docs to update

- ADR 0020 §9, `docs/capabilities/manifest.toml` if a row changes

## Risks and open questions

- None known

## Definition of done

- [ ] Claimed: this file moved `ready/` → `ongoing/` on `main`
- [ ] Work PR opened; **PR** field filled in
- [ ] `/code-review` process followed
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR
