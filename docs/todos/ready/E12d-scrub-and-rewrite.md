# E12d — Apply redactions: scrub annotations, fields, metadata, navigation and attachments

| Field | Value |
| --- | --- |
| ID | `E12d` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E8c](../done/E8c-acroform-field-model.md), [E11d](../done/E11d-sanitiser.md), [E12c](./E12c-apply-content-removal.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12d-scrub-other-layers` |
| PR title | `feat(redact): scrub annotations, fields, metadata, navigation and attachments` |
| Size | L (400–800) |
| PR | — |

## Goal

The layers part of `ApplyRedactions`, still behind E12c's gate: remove what lies under each area outside the page content (annotations, widgets) and every copy of the redacted text elsewhere (comments, field values and appearances, Info, XMP at document and object level, `/PieceInfo`, outline titles, named destinations, page labels, attachment names and bodies, scripts, thumbnails), replacing matches with a fixed text so nothing encodes their length.

## Context

- **Design (Paper):** [G10 Apply redactions and verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E12 feature plan §4](../../plans/editor/e12-redaction.md#4-scrubbing-every-other-layer-e12d): the table of layers, the fixed replacement `[redacted]`, which text is scrubbed
- [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do) (table of layers)
- E11d's walk and `Budget` (`laminapdf-ops/src/sanitise/walk.rs`); E8c's field model and E4's appearance builders regenerate what changes

## Scope

**In scope**

- The text to scrub: each mark's removed text (whitespace collapsed, NFKC, case-insensitive) plus the payload's `terms`; strings compared after decoding (PDFDocEncoding, UTF-16, UTF-8, hex)
- Annotations: those meeting an area go with popups and replies; matches in `/Contents`, `/RC`, `/T`, `/Subj` and replies replaced and appearances regenerated, or the annotation removed when it can't be
- Form fields: widgets meeting an area lose appearance, `/V` and `/DV`; matching values cleared and regenerated; XFA removed (`RemoveXfa`)
- Metadata: Info, document XMP, object-level `/Metadata`, `/PieceInfo`
- Navigation: outline titles, page labels, named destinations renamed with every reference
- Attachments: names and descriptions replaced; bodies searched (UTF-8, UTF-16, ZIP-based office files within the budget); a match or an unsearchable body recorded as a leak for E12i's report, with the fix **Remove attachment**
- Scripts holding a term removed; `/Thumb` removed on every page with a mark

**Out of scope** (and which todo covers it)

- The structure tree and fonts: [E12h](E12h-fonts-and-tags.md)
- The full rewrite, the verification report, the redact-then-sign test, ungating: [E12i](E12i-verify-and-ungate.md)
- The apply dialog: [E12j](E12j-apply-dialog-and-report.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Term matching and the fixed replacement
- [ ] Annotations and fields
- [ ] Metadata and navigation
- [ ] Attachments, scripts, thumbnails
- [ ] Fixtures: `layers.pdf` (plan §9)

## Acceptance criteria

- [ ] On `layers.pdf`, no secret marker is left in any string or decoded stream outside the page content, except an attachment body recorded as a leak
- [ ] Every replacement is the fixed text, whatever the match's length
- [ ] A renamed destination is still reached by every link and outline item that used it
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Layer fixtures, one test per layer of plan §4
- Fuzz: the `redact` target on mutated `layers.pdf`

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §4
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- Regenerating a third party's appearance may change its look; the report lists each regenerated annotation and field

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
