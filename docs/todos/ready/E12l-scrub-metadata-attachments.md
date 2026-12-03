# E12l — Apply redactions: scrub metadata, attachments and catalog layers

| Field | Value |
| --- | --- |
| ID | `E12l` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11d](../done/E11d-sanitiser.md), [E12c](../ongoing/E12c-apply-content-removal.md), [E12d](./E12d-scrub-annotations-fields-actions.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12l-scrub-metadata-attachments` |
| PR title | `feat(redact): scrub metadata, attachments and catalog layers` |
| Size | L (400–800) |
| PR | — |

## Goal

The second layers part of `ApplyRedactions`, behind the `cfg`: every copy of a term in Info and every XMP packet, attachments wherever they sit, optional-content names, threads, web-capture data and page templates; `/PieceInfo`, thumbnails and XMP thumbnails removed whole; and after the signature override, `/DSS` and signature appearances.

## Context

- [E12 feature plan §4](../../plans/editor/e12-redaction.md#4-scrubbing-every-other-layer-e12d-e12l): the rows marked E12l, and "Unmarked copies"
- E12d's term matcher; E11d's walk, `Budget` and attachment finder (`StripAttachments`)

## Scope

**In scope**

- Metadata: Info and every XMP packet (document, page, image, font) searched; matches replaced; XMP written again without its original padding; `xmpGImg` thumbnails removed
- `/PieceInfo` removed whole on every object
- Attachments wherever they sit: `/EmbeddedFiles`, `/AF` on the catalog, pages, annotations and structure elements, File Attachment annotations, `/Collection`, RichMedia and 3D assets; names and descriptions replaced; a body that isn't plain text or a ZIP-based office file parsed within the budget can't be searched and counts as a leak, as a match does (fix: **Remove attachment**); the ZIP reader is a small one in `laminapdf-ops` over `miniz_oxide` (MIT, Apache-2.0 or Zlib), its members' XML read by `quick-xml` (MIT), both already core dependencies, so no new crate; record the WebAssembly module's size
- `/OCProperties` group names, `/Threads` and bead `/I` info, `/SpiderInfo` and web-capture names searched and replaced
- Page `/Templates`: a template holding a term is removed from the names tree with its page and listed (it can't be marked)
- Every `/Thumb` removed
- With `invalidate_signatures`: `/DSS` and each signature widget's appearance removed
- Hidden unmarked copies (off layers, invisible or white text) recorded as leaks for E12i's "Unmarked copies" row

**Out of scope** (and which todo covers it)

- The report: [E12i](E12i-verify-and-report.md); the save-time scan: [E12n](E12n-save-scan-and-rewrite.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Metadata and XMP
- [ ] `/PieceInfo` and thumbnails
- [ ] Attachments
- [ ] Catalog layers and templates
- [ ] `/DSS` after the override
- [ ] Fixtures: `catalog.pdf`, `signed-dss.pdf` (plan §10)

## Acceptance criteria

- [ ] On `catalog.pdf`, no secret marker is left in Info, any XMP packet or an attachment name; no `/PieceInfo`, `/Thumb` or `xmpGImg` remains; the `.docx` attachment's match and any unsearchable body are leaks
- [ ] The rewritten XMP has no padding from the original packet
- [ ] On `signed-dss.pdf` with the override, no `/DSS` and no signature appearance remain
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- One test per row of plan §4 marked E12l; the `redact` fuzz target on mutated `catalog.pdf`

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §4
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- E12l is one of the two todos most likely to pass the budget (plan §9); if it does, attachments split out
- ZIP parsing in core is new; it reads within the budget and treats anything it can't read as unsearchable (fail closed)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
