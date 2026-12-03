# E12d — Apply redactions: scrub annotations, fields, actions and scripts

| Field | Value |
| --- | --- |
| ID | `E12d` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E8c](../done/E8c-acroform-field-model.md), [E11d](../done/E11d-sanitiser.md), [E12c](../ongoing/E12c-apply-content-removal.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0021](../../decisions/0021-pdf-javascript-policy.md) |
| Branch | `feat/e12d-scrub-annotations-fields-actions` |
| PR title | `feat(redact): scrub annotations, form fields, actions and scripts` |
| Size | L (400–800) |
| PR | — |

## Goal

The first layers part of `ApplyRedactions`, behind the `cfg`: the shared term matcher and fixed replacement, then annotations and widgets under each area, every copy of a term in annotations, form fields, actions, outline titles, page labels and destination names, and every script, so the redacted text doesn't survive outside the page content.

## Context

- **Design (Paper):** [G10 Apply redactions and verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E12 feature plan §4](../../plans/editor/e12-redaction.md#4-scrubbing-every-other-layer-e12d-e12l): the terms, the fixed replacement `[redacted]`, the rows marked E12d
- [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do) (table of layers)
- E11d's walk and `Budget`, and `StripActiveContent`'s script removal; E8c's field model and E4's appearance builders regenerate what changes

## Scope

**In scope**

- The term matcher shared with E12l, E12i and E12n (plan §4): NFKC (tables pinned in E12b), case folding, whitespace collapse; whole-word sequences (UAX #29) in spaced scripts and substrings in Han, Hiragana, Katakana, Thai, Lao, Khmer and Myanmar; terms under three characters matched only as an exact whole value (a field value, an Info entry, a title, a label); every term or layer left unsearched recorded for the "Terms not searched" warning; decoded strings and names (PDFDocEncoding, UTF-16, UTF-8, hex, `#xx`); the fixed replacement `[redacted]`
- Annotations: those meeting an area go with popups and replies; matches in `/Contents`, `/T`, `/Subj`, replies and `/RC` (matched across XHTML spans, rewritten as plain text) replaced and appearances regenerated, or the annotation removed when it can't be
- Form fields: widgets meeting an area lose appearance, `/V` and `/DV`; matches in values, `/Opt`, `/RV`, `/TU` and `/MK` captions replaced and appearances regenerated; XFA removed (`RemoveXfa`)
- Actions: `URI`, `GoToR` and `Launch` file specifications, `SubmitForm` URLs, remote `/D` names searched in links, outline items and every `/A` and `/AA`; a match replaces the string or removes the action
- Navigation: outline titles and page labels replaced; named destinations renamed with every reference
- Scripts: all JavaScript removed (document scripts, `/OpenAction`, every `/AA`, field format and keystroke scripts), as `StripActiveContent` does, and listed

**Out of scope** (and which todo covers it)

- Metadata, attachments, catalog layers, thumbnails, `/DSS`: [E12l](E12l-scrub-metadata-attachments.md)
- The structure tree and fonts: [E12m](E12m-fonts-and-tags.md)
- The verification report: [E12i](E12i-verify-and-report.md); the save-time scan: [E12n](E12n-save-scan-and-rewrite.md); ungating: [E12o](E12o-ungate-and-sdk.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Term matcher and the fixed replacement
- [ ] Annotations
- [ ] Form fields
- [ ] Actions and navigation
- [ ] Scripts
- [ ] Fixtures: `layers.pdf` (plan §10)

## Acceptance criteria

- [ ] On `layers.pdf`, no secret marker is left in any annotation, field, action, outline, label or destination string, `/RC` split across spans included
- [ ] Every replacement is the fixed text, whatever the match's length
- [ ] On `text-short-terms.pdf`, initials and a two-digit value are replaced where a field value or Info entry equals them and nowhere else, and are listed under "Terms not searched" for longer text; the CJK name matches as a substring
- [ ] A default term that is a whole stretch (an email address) doesn't replace a URI that holds only its domain
- [ ] A renamed destination is still reached by every link and outline item that used it
- [ ] No JavaScript remains after an apply
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- One test per row of plan §4 marked E12d; the `redact` fuzz target on mutated `layers.pdf`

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
