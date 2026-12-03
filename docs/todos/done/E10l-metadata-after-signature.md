# E10l — Metadata updates after a signature are permitted

| Field | Value |
| --- | --- |
| ID | `E10l` |
| Status | `done` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10h](./E10h-revision-diff-and-attacks.md) |
| ADRs | Amends ADR 0020 §8 |
| Branch | `feat/e10l-metadata-after-signature` |
| PR title | `feat(sign): permit metadata updates after a signature` |
| Size | S (50–200) |
| PR | [#960](https://github.com/laudebugs/laminapdf/pull/960) |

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

- [x] Judge: the four metadata changes are `permittedLtv` at every level
- [x] ADR 0020 §8 amendment and the known-limits sentence
- [x] Attack corpus and `check_attacks.py`, including the real pyHanko LTA files
- [x] Fuzz seeds and regression inputs
- [x] SDK and WASM docs and types if they change; `cargo xtask gen codes` if sources change
- [x] Capability rows, if affected (none: F.10 names no verdict)

## Acceptance criteria

- [x] A pyHanko archival update that writes `/Info` is `permittedLtv` on a `/P 1` certified file
- [x] A metadata change plus any other change is judged by the other change
- [x] `check_attacks.py` passes with no `milder_because` left for a metadata case
- [x] The planner still refuses to write metadata under a certification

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

- [x] Claimed: this file moved `ready/` → `ongoing/` on `main`
- [x] Work PR opened; **PR** field filled in
- [ ] `/code-review` process followed
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR

## Outcome

Built: `MetadataChanged` is class `PermittedLtv`, so a revision that changes only `/Info`, the XMP stream or the catalog `/Version` is `permittedLtv` at every level, `/P 1` included; with anything else it is judged by the rest. The real pyHanko archival updates (`pyhanko-lta-at-p1`, `pyhanko-lta2-at-p1`) are `permittedLtv` with no finding, and `fixtures/signed/two-signatures.pdf`'s first signature is `formFill` (the second signature) where it was `other`.

The allowance is narrow (`revdiff/metadata.rs`, ADR 0020 amendment of 2026-12-02): what the metadata reaches is judged last, once every walk is done; only the `/Info` dictionary and the XMP stream themselves are metadata, and only where no walk reaches them in another context: an object they name, or a root reached otherwise, is judged as anything else a viewer follows; a moved or rewritten `/Info` must name a dictionary and `/Metadata` a stream held in the file, unfiltered or deflated once (after an optional identity crypt filter, as pyHanko writes on encrypted files with `/EncryptMetadata false`), neither reached nor named otherwise (the form's `/CO`, `/Obj` and `/Data` count, though the walk does not follow them), or the root is `catalogChanged`; a direct `/Metadata` is `catalogChanged`; `/Version` may only be raised to a version that exists (lowered, removed, a string, a reference or no version is `catalogChanged`); a trailer `/Info` moved or dropped, which E10h did not see at all (`none`), is `metadataChanged`. Work stays counted: a 10,000-entry `/Info` and a 9 MiB XMP rewrite are `permittedLtv` within the standard budget and `limitReached` within a small one.

Judgement calls: an XMP stream with a filter chain, `/DecodeParms` or an external file is not metadata (no writer makes one; the classifier never decodes it either way); a new or changed object that the document information names is not metadata, as in pyHanko (an `/Info` with indirect values written after a signature is `other`); a `/Version` equal to the declared one is allowed. pyHanko allows any `/Info` and `/Version`: on the misshapen roots and the `/Version` abuse it is the milder one, and the corpus records its answer beside lamina's `other`.

Corpus: 50 new files (the four changes at each level and on a file that has them, mixed with a content change, a fill, an annotation and other catalog keys, the metadata pointing at a page, a font, a field, the page content and a revived reference, misshapen roots, and `/Version` lowered, removed or garbled); `check_attacks.py` passes on all 142 against pyHanko 0.38.0, with no `milder_because` on a metadata case, and `--make-lta` also updates the level-1 file that has XMP (`pyhanko-lta-with-metadata-at-p1`, `permittedLtv`).

Review round 1 (each code finding first as a failing test): the identity crypt filter pyHanko writes on XMP is accepted, another crypt filter is not; objects the form's `/CO` names (and `/Obj`, `/Data`) count as reached otherwise, so a `/CO` entry that is also the `/Info` is no metadata; XMP and `/Version` cases at level 3 and under an approval signature; ADR known limits for metadata that scripts and processors read (owner question [#962](https://github.com/laudebugs/laminapdf/issues/962)) and for XMP compared as bytes. Four of them are new `revision_diff` seeds.
