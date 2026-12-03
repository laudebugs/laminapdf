# E10l — Metadata updates after a signature are permitted

| Field | Value |
| --- | --- |
| ID | `E10l` |
| Status | `ongoing` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10h](../done/E10h-revision-diff-and-attacks.md) |
| ADRs | Amends ADR 0020 §8 |
| Branch | `feat/e10l-metadata-after-signature` |
| PR title | `feat(sign): permit metadata updates after a signature` |
| Size | S (50–200) |
| PR | — |

## Goal

Classify a change to `/Info`, the XMP stream, the catalog `/Version` or the catalog `/Metadata` after a signature as `permittedLtv` with the reason `metadataChanged`, at every DocMDP level, as the owner decided in [#894](https://github.com/laudebugs/laminapdf/issues/894).

## Context

- [E10h](../done/E10h-revision-diff-and-attacks.md) built the revision classifier to the letter of ADR 0020 §8, which makes these changes `Other`. pyHanko allows them and writes the document information with every archival update, so files it makes show their earlier signatures as modified.
- The owner decided to permit them. The reason name `metadataChanged` stays; its class changes from forbidden or `Other` to permitted.
- Files that already carry the reason in the attack corpus and in the pyHanko comparison keep it; only their verdict changes.

## Scope

**In scope**

- `crates/laminapdf-sign/src/revdiff`: the judge treats `/Info`, XMP, catalog `/Version` and catalog `/Metadata` as `permittedLtv` at every DocMDP level (`/P 1` included), with the reason `metadataChanged`; a revision that also changes anything else is judged by the other changes
- ADR 0020 §8: the rule, in a short amendment, and the "known limits" sentence that says an `/Info` update is `Other`
- The attack corpus (`crates/laminapdf-sign/tests/attacks.rs`) and `fixtures/signed/check_attacks.py`: the metadata cases, with their `milder_because` notes dropped now that lamina agrees with pyHanko, and the allowance for `metadataChanged` in the real pyHanko LTA files (`pyhanko-lta-at-p1`, `pyhanko-lta2-at-p1`) replaced by the expected verdict
- The fuzz seeds and regression inputs that name the old verdict
- SDK, WASM docs and types, only if the reason's class or the enum changes; the generated explain files come from `cargo xtask gen codes`
- Capability rows, if one describes the old behaviour

**Out of scope** (and which todo covers it)

- Writing metadata under a certification: the planner keeps refusing it ([E10f](../done/E10f-certification-and-locking.md))
- The render comparison for appearance swaps: [E10j](../ready/E10j-signature-ui.md) and E14b ([#895](https://github.com/laudebugs/laminapdf/issues/895))

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): none new
- **Crates and packages:** `laminapdf-sign`; `laminapdf`, `@laminapdf/sdk` only if types change
- **`SaveConstraint`:** unchanged; the planner still refuses to write metadata under a certification
- **Web vs desktop:** the same on both
- **Server features:** none
- **Capability-matrix rows to flip:** none expected; check the signing rows

## Tasks

- [ ] Judge: the four metadata changes are `permittedLtv` at every level
- [ ] ADR 0020 §8 amendment and the known-limits sentence
- [ ] Attack corpus and `check_attacks.py`, including the real pyHanko LTA files
- [ ] Fuzz seeds and regression inputs
- [ ] SDK and WASM docs and types if they change; `cargo xtask gen codes` if sources change
- [ ] Capability rows, if affected

## Acceptance criteria

- [ ] A pyHanko archival update that writes `/Info` is `permittedLtv` on a `/P 1` certified file
- [ ] A metadata change plus any other change is judged by the other change
- [ ] `check_attacks.py` passes with no `milder_because` left for a metadata case
- [ ] The planner still refuses to write metadata under a certification

## Post-merge checks

None.

## Tests

- Corpus cases for `/Info`, XMP, `/Version` and `/Metadata` at each DocMDP level, and the mixed case
- `fixtures/signed/check_attacks.py` against pyHanko

## Docs to update

- ADR 0020 §8, `docs/design/paper/sign-protect-redact.md` (the E10h deviation on `/Info`)

## Risks and open questions

- A Metadata stream replaced by a different object type must still be judged by its content

## Definition of done

- [ ] Claimed: this file moved `ready/` → `ongoing/` on `main`
- [ ] Work PR opened; **PR** field filled in
- [ ] `/code-review` process followed
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR
