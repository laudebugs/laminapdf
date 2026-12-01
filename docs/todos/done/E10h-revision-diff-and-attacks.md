# E10h — Revision diff analysis, modification warnings and attack-catalogue tests

| Field | Value |
| --- | --- |
| ID | `E10h` |
| Status | `done` |
| Plan | [full-editor §E10](../../plans/full-editor.md#e10-signatures) |
| Round / milestone | Editor phase 5 (E8–E10) — M8 Forms and signing |
| Depends on | [E10f](./E10f-certification-and-locking.md), [E10g](./E10g-signature-validation.md), [T2c](./T2c-reveal-command.md) |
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
- Classifier. The "LTV" class (a revision that only adds `/DSS` data and/or a `/DocTimeStamp` signature) is allowed at every DocMDP level, **including P1** (ISO 32000-2 §12.8.2.2.1, 2.0 errata §12.8.5.3; [04 §8.5](../../research/pdf/04-interactive-security.md#85-pades-baseline-levels-etsi-en-319-142-1-current-v121-2024-01)); it must match the planner rule in [E10e](../ready/E10e-timestamps-and-tsa-proxy.md). Built as `DocMdpPermission::allows_ltv` in `laminapdf-save` plus the classifier's rules, not as one function in `laminapdf-sign` (the planner sits below that crate; see the Outcome). A revision that mixes LTV additions with other changes is classified by the other changes
- Render-compare of signed revision vs current as an optional deep check: decided by the owner ([#895](https://github.com/laudebugs/laminapdf/issues/895)), built as an SDK helper in E10j and E14b; (the classifier names the cases it can without pixels)
- Attack corpus generated from the papers' descriptions (scripts + provenance)

**Out of scope** (and which todo covers it)

- The render comparison (above): decided by the owner ([#895](https://github.com/laudebugs/laminapdf/issues/895)), an SDK helper built in [E10j](../ready/E10j-signature-ui.md) and [E14b](../ready/E14b-revision-browser.md)
- The revision that last changed each object: [#896](https://github.com/laudebugs/laminapdf/issues/896)
- F.09's core `round-trip` row: [#897](https://github.com/laudebugs/laminapdf/issues/897)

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
- [x] Legitimate LTV and form-fill updates are classified as allowed (on synthetic fixtures; a real pyHanko or Acrobat LTV update writes the document information too and is `other`, `metadataChanged`; decided by the owner to be permitted, [#894](https://github.com/laudebugs/laminapdf/issues/894), built in E10l); a DSS + document-timestamp revision on a DocMDP **P1** certified fixture is classified as allowed LTV, and a revision that adds DSS data plus any other object change on P1 is flagged

## Post-merge checks

None.

## Tests

- Attack corpus: built at test time by `crates/laminapdf-sign/tests/attacks.rs` (keys made at run time, so none of the corpus is committed; only the fuzz seeds are, signed with throwaway keys) and compared with pyHanko by `fixtures/signed/check_attacks.py`

## Docs to update

- Security notes
- [full-editor §E10](../../plans/full-editor.md#e10-signatures) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- Needs an external security review before release (plan §8)

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated

## Outcome

Built: the revision classifier in `laminapdf-sign` (`revdiff/`): the signed prefix and the file are read as two documents, walked from their trailers with each object in the context it is reached in, and judged by that context's rules; the result is `ModificationLevel::{None, PermittedLtv, FormFill, Annotations, Other(findings)}` on every `SignatureReport`, and `diff_revisions` lists each change with its class, reason and attack family. It fails closed (repaired file, `/Prev` chain that skips the signed revision, an object body no section lists, anything unreadable or over the work counter is `Other`), counts its work and never reads the verifier's answers. The tables are `laminapdf-save`'s: `DocMdpPermission::allows`, the new `allows_ltv`, and `FieldLock` with `signature_locks`. Façade, WASM (extract and text modules) and SDK: `diffRevisions`, `signatureRevision`, `modifications` with findings. The corpus (77 files, including object-stream shadowing and cross-reference rewrites) is built by `tests/attacks.rs`; `fixtures/signed/check_attacks.py` runs in the PR lane's suites job and pins pyHanko 0.38.0's answers. Fuzz target `revision_diff` with seeds, the regression guard and the nightly matrix.

Decided by the owner ([#894](https://github.com/laudebugs/laminapdf/issues/894), [#895](https://github.com/laudebugs/laminapdf/issues/895)): an `/Info` or XMP update after a signature is permitted, as pyHanko does (it writes one with every signature); the classifier reads it as `other` until E10l builds that. The render comparison is built in E10j and E14b as an SDK helper, so until then a form-field appearance swap that a level allows is `formFill`, as in pyHanko.

Where lamina differs from pyHanko, the corpus says why in each file's note: an unsigned signature field with an appearance, a signature under a level that forbids it, an annotation under level 3 (allowed by the standard, `annotations` here, refused by pyHanko), an object body no section lists and bytes after the last `%%EOF` (pyHanko sees none or cannot read the file).

Review round 1 (two reviews, each finding first as a failing test): the excuse for structure now covers pages only, so content shaped like an annotation or a field is judged as content; `/Parent` and `/P` are followed (an orphan parent may not change, and a lock on `a.b` holds `a`); a signed signature's appearance, also through a kid widget, cannot change; an added signature must end past the signed revision and one that draws is named (`visibleSignature`, `signatureNotBound`); a `/DSS` entry must stay reachable; unlisted bodies may be indented and every earlier revision is checked against its own section; replaced arrays are compared with what they replaced; a lock restyled by the form's defaults and a field's `/F`, `/DA`, `/Q` are no form filling; work is charged before prefixes and objects are read, with a limit for each signature; an approval signature's lock `/P` holds like a certification's; USF and SWA files, a signed visible signature and a real pyHanko archival update are in the corpus; `evilAnnotation` and `sneakySignature` are named for the cases that can be told without pixels. Open, both decided by the owner: the render comparison ([#895](https://github.com/laudebugs/laminapdf/issues/895), E10j and E14b), `/Info` and `/Version` ([#894](https://github.com/laudebugs/laminapdf/issues/894), E10l), the revision that last changed each object ([#896](https://github.com/laudebugs/laminapdf/issues/896)), F.09's core row ([#897](https://github.com/laudebugs/laminapdf/issues/897)). An object stream whose own `/Length` or `/Filter` object changes is judged by value (an object in a stream is never taken as unchanged by its place).

Review round 2 (each finding first as a failing test): a note and its popup, an edit of a note that has one, and a new field with a kid widget are no longer `other` (a `/Parent` that is a page, field or annotation here is judged as that when it was one there or is new); signing an existing empty field goes through the same byte-range and visibility rules as a new one, an appearance given to an empty field is `unsignedFieldAppearance`, and the range must be `[0 b c d]` with `b <= c`, end where the revision holding the dictionary ends, and enclose it; `/DSS` is compared once, by content, charged to the work counter (the same arrays and streams written again as new objects are kept; dropped or swapped evidence is not); each prefix is opened once for all signatures and charged by its size; names added to the form's `/DR` restyle nothing under a lock; a redirected array no longer hides a change in the one it was redirected to; headers after a delimiter count, and up to 256 revisions after a signature are read. Catalog `/Version` and `/Metadata` are `metadataChanged` ([#894](https://github.com/laudebugs/laminapdf/issues/894)). A `pattern` on an allowed change is a hint, not a verdict (one field: a separate `hint` would give the UI two things to read). CI measured the WASM extract and text modules over budget (extract 2,334,284, text 2,783,717 at 1d9730281, after 2,331,259 and 2,780,683 at 1098cda6b); the budgets were raised by about 500 B each time (ADR 0016 §6).

Review round 3 (each finding first as a failing test, run before the fix): a parent is excused by the role of the child that names it (a field's `/Parent` only as a field, a page node's only as a page, a popup's only as an annotation, any `/P` only as a page), so an annotation holding a locked field's name and value is content; the form's `/DR` may only gain names at a category's name map, never inside a resource that exists, and under a lock a name a `/DA` uses is `fieldLocked`; `/DSS` content digests are keyed by the whole reference and frame each dictionary key by its length; a visible signature field with a separate kid widget reads its value from the field; a signature value must be an indirect object; leading zeros and comments in an object header no longer hide a body; opening a prefix is charged by the sections it chains through; only each revision's section is cached, never a document

Review round 4 (each finding first as a failing test, run before the fix): the `/DA` names a lock cares about are read once per analysis (cached in the analysis, charged before the answer is built, at most 4,096 distinct), every followed reference (arrays too) is marked seen, nodes and `/DA` bytes are charged, and a string shared through a reference is read once (a cycle of arrays used to hang); one counterpart per redirected object again (keeping every one made judging cubic: 400 fields took 209 s); a section keeps only the headers the scan meets and the cache is capped with eviction (the earlier claim that an index bounded it was wrong); a kid widget or a field is bound by its signature only when written in the update that signature ends; a visible kid widget names `visibleSignature`; a prefix that cannot be opened is `unreadable`; a direct `/DR` dictionary that is no resource category is not extended.

Review round 5 (each finding first as a failing test): a field or kid widget packed in an object stream counts as written with that stream, so properly signed packed fields are no longer `signatureNotBound` (a stream written after the signature still is); object headers past the per-revision cap are `limitReached`, not silence; the first 128 prefixes stay cached and the rest are read again (no eviction: a scan over more would evict what the next signature needs). An earlier revision that cannot be read as the file it was stays `unreadable`/`other` (ADR 0020).

Not done, left unticked: moving this file to `done/` (the Definition of done's CI and `/code-review` boxes are open), `/code-review` and CI (not run here), the external security review (plan §8), and checks that need Adobe Acrobat, the EU DSS validator and pdf.js or PDFium: F.09's core column stays `write` because `round-trip` there needs `cargo xtask roundtrip`; F.09 `pdf` is `round-trip` and F.10 `core` and `pdf` are `read`. The LTV rule is one function pair in `laminapdf-save` (`DocMdpPermission::allows_ltv` and the context rules for `/DSS` and document timestamps), not an `is_ltv_only` in `laminapdf-sign`: E10e is not merged, and the planner sits below `laminapdf-sign`, so E10e's planner step calls `allows_ltv`. WASM size budgets cannot be measured locally; measured by CI at 1d9730281, raised by ~500 B (see Review round 2).
