# E12m — Apply redactions: font residue and the structure tree

| Field | Value |
| --- | --- |
| ID | `E12m` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7i](../done/E7i-structure-and-conformance-maintenance.md), [E12c](../done/E12c-apply-content-removal.md), [E12d](./E12d-scrub-annotations-fields-actions.md) |
| ADRs | Uses ADR 0022 §4; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12m-fonts-and-tags` |
| PR title | `feat(redact): drop font residue and replacement text of redacted content` |
| Size | L (400–800) |
| PR | — |

## Goal

The last removal part of `ApplyRedactions`, behind the `cfg`: fonts whose shown glyphs changed lose the `ToUnicode` and `/Differences` entries nothing shows any more and are cut to the glyphs still shown, Type 1 included, and the structure tree loses every `/ActualText`, `/Alt`, `/E` and `/T` that repeats removed text or holds a term, including the named property lists and forms' structure elements E11h could only list ([#928](https://github.com/laudebugs/laminapdf/issues/928), [#929](https://github.com/laudebugs/laminapdf/issues/929)).

## Context

- [E12 feature plan §3.6](../../plans/editor/e12-redaction.md#36-fonts-and-tags-e12m)
- ADR 0022 §4 (tagging survives an edit; emptied elements leave their parent); E7i's structure maintenance
- `subsetter` (workspace dependency, used by `laminapdf-build`); E12d's term matcher
- E12m doesn't depend on E12g: it edits fonts and the structure tree, not content streams. E12g's pruning drops what it is told was replaced: a font E12m replaces with an edited copy joins the `originals` that `settle` in `redaction/apply/graph.rs` takes. E12g left the refusal of a removed Type 3 glyph whose font has a procedure that shows text or draws an `XObject` in place; cutting those procedures lifts it

## Scope

**In scope**

- `ToUnicode` and `/Differences` entries pruned for codes nothing shows; TrueType, CFF and OpenType programs cut through `subsetter`; Type 1 programs cut by editing `CharStrings` (decrypt, drop, re-encrypt); Type 3 `/CharProcs` dropped; `/CharSet` and `/CIDSet` rewritten
- A program that can't be cut becomes a report warning that needs acknowledgement before saving (E12n)
- Structure tree: `/ActualText`, `/Alt` and `/E` cleared on glyph-losing elements and their ancestors; any element's `/ActualText`, `/Alt`, `/E` or `/T` holding a term cleared; emptied elements pruned with the `/ParentTree`; named property lists in `/Properties` (#929) and forms' structure elements (#928) cleared; a blanked figure loses `/Alt`

**Out of scope** (and which todo covers it)

- The sanitiser's own handling of #928 and #929: they stay open for `StripHiddenContent`, which can reuse this PR's code in a follow-up
- Ungating: [E12o](E12o-ungate-and-sdk.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`, `laminapdf-content`
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Fonts, Type 1 included
- [ ] Structure tree
- [ ] Fixtures: `tagged.pdf`, `font-subset.pdf`, `font-type1.pdf`, `font-cidset.pdf` (plan §10)

## Acceptance criteria

- [ ] On each font fixture, the glyph only the secret used is gone from the font program, no `ToUnicode` entry maps it, and `/CharSet` or `/CIDSet` matches the program
- [ ] On `tagged.pdf`, no `/ActualText`, `/Alt`, `/E`, `/T`, named property list or form structure element holds a secret marker
- [ ] veraPDF reports nothing new on a redacted PDF/UA fixture apart from the pruned elements it names
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit and fixture tests; pdf.js and PDFium extract no secret from the fonts' `ToUnicode`

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.6
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- `subsetter` may refuse some fonts; each refusal becomes the acknowledgement warning, as for a Type 1 program that can't be read

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
