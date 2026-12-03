# E12h — Apply redactions: font residue and the structure tree

| Field | Value |
| --- | --- |
| ID | `E12h` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7i](../done/E7i-structure-and-conformance-maintenance.md), [E12c](./E12c-apply-content-removal.md) |
| ADRs | Uses ADR 0022 §4; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12h-fonts-and-tags` |
| PR title | `feat(redact): drop font residue and replacement text of redacted content` |
| Size | M (200–400) |
| PR | — |

## Goal

The last removal part of `ApplyRedactions`, still behind E12c's gate: fonts whose shown glyphs changed lose the `ToUnicode` and `/Differences` entries nothing shows any more and are re-subset to the glyphs still shown, and the structure tree loses the `/ActualText`, `/Alt` and `/E` that repeat removed text, including the named property lists and forms' structure elements E11h could only list ([#928](https://github.com/laudebugs/laminapdf/issues/928), [#929](https://github.com/laudebugs/laminapdf/issues/929)).

## Context

- [E12 feature plan §3.4](../../plans/editor/e12-redaction.md#34-fonts-and-tags-e12h)
- ADR 0022 §4 (tagging survives an edit; emptied elements leave their parent); E7i's structure maintenance
- `subsetter` (workspace dependency, used by `laminapdf-build`)

## Scope

**In scope**

- `ToUnicode` and `/Differences` entries pruned for codes nothing shows; TrueType, CFF and OpenType programs re-subset through `subsetter`; Type 3 `/CharProcs` dropped; Type 1 programs kept and listed as a report warning
- `/ActualText`, `/Alt` and `/E` cleared on elements that lost glyphs and their ancestors; emptied elements pruned with the `/ParentTree`; named property lists in `/Properties` (#929) and forms' structure elements (#928) cleared; a figure whose image was blanked loses `/Alt`

**Out of scope** (and which todo covers it)

- The sanitiser's own handling of #928 and #929: they stay open for `StripHiddenContent`, which can reuse this PR's code in a follow-up
- Ungating: [E12i](E12i-verify-and-ungate.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-ops`, `laminapdf-content`
- **`Op` variants:** `ApplyRedactions` (extended)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Fonts
- [ ] Structure tree
- [ ] Fixtures: `tagged.pdf`, `font-subset.pdf` (plan §9)

## Acceptance criteria

- [ ] On `font-subset.pdf`, the glyph only the secret used is gone from the font program and no `ToUnicode` entry maps it
- [ ] On `tagged.pdf`, no `/ActualText`, `/Alt` or `/E`, named property list or form structure element holds a secret marker
- [ ] veraPDF reports nothing new on a redacted PDF/UA fixture apart from the pruned elements it names
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit and fixture tests; pdf.js and PDFium extract no secret from the fonts' `ToUnicode`

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.4
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- `subsetter` may refuse some fonts; each refusal keeps the program and lists it, as for Type 1

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
