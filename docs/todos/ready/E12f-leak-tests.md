# E12f — Redaction leak tests across pdf.js, PDFium, pypdf and pdftotext; round close

| Field | Value |
| --- | --- |
| ID | `E12f` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12e](./E12e-sensitive-search.md), [E12i](./E12i-verify-and-ungate.md), [T2b](../done/T2b-check-failed-redactions.md), [X3a](../done/X3a-nightly-lane.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `test/e12f-leak-tests` |
| PR title | `test(redact): cross-tool leak and revision-drop suite` |
| Size | M (200–600) |
| PR | — |

## Goal

The plan's proof: for a redaction fixture set (text, images, vectors, annotations, forms, metadata, OCR layer, incremental history, tagged), redacted strings cannot be extracted with pdf.js, PDFium, pypdf or pdftotext, images show blanked pixels, glyph-position leaks are absent, and no previous revision survives; verify E12 rows.

## Context

- [full-editor §E12](../../plans/full-editor.md#e12-redaction)
- [E12 feature plan §10 and §11](../../plans/editor/e12-redaction.md#10-fixtures): the fixture set and the leak suite's row

## Scope

**In scope**

- Fixture set with secret markers: every fixture of plan §10, redacted, with the marks applied by the public op
- Four-extractor harness: pdf.js, PDFium, pypdf and pdftotext extract text; pypdf also reads metadata, outlines, annotations and attachments; lamina's own extractor too
- Byte check: `qpdf --qdf` decompresses each output, and the result is grepped for every marker in every encoding of plan §4 (PDFDocEncoding, UTF-16BE and LE, UTF-8, hex strings)
- Pixel check: every image drawn in an area is decoded and its pixels there checked directly; pdf.js and PDFium render each page with the overlay stream left out
- Fuzz: the `redact` target runs in the nightly with the full `verify_redactions` plus a marker scan as its oracle
- Glyph-position check: `width-a` and `width-b` give identical bytes, and no gap's width depends on the removed text (plan §3.2)
- Revision check
- Nightly + PR lane

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction; `G.07` search sensitive content to redact
- **Crates and packages:** tests
- **`SaveConstraint`:** no new save behaviour beyond the round's: `RequiresRewrite`, no prior revisions kept
- **Web vs desktop:** n/a
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** verifies G.06, G.07

## Tasks

- [ ] Fixtures
- [ ] Harness
- [ ] CI wiring

## Acceptance criteria

- [ ] `laminapdf check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` warning on any redacted fixture ([T2b](../done/T2b-check-failed-redactions.md))
- [ ] Zero secret markers recovered by any tool on any fixture, in text, metadata, outlines, annotations, attachments or the decompressed bytes
- [ ] Every image area decodes to the fill; every page rendered without the overlay shows only background or fill in its areas
- [ ] Suite runs on every PR touching `laminapdf-content` or redaction code

## Post-merge checks

- [ ] The leak suite is green in the first scheduled nightly run on `main` (the full corpus × every extraction tool; the PR lane runs a subset). Link the run in a follow-up PR or the done todo

## Tests

The suite itself.

## Docs to update

- `fixtures/README.md`
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- pdftotext (GPL) runs as an external CLI only (ADR 0019)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
