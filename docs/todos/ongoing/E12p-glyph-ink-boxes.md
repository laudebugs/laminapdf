# E12p — Per-glyph ink boxes for outline fonts

| Field | Value |
| --- | --- |
| ID | `E12p` |
| Status | `ongoing` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](../done/E12c-apply-content-removal.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e12p-glyph-ink-boxes` |
| PR title | `feat(text): per-glyph ink boxes for outline fonts` |
| Size | M (200–400) |
| PR | — |

## Goal

Fill `laminapdf_text::Glyph::ink` for TrueType, CFF and Type 1 glyphs, not only Type 3, so a mark that meets a glyph's ink (an italic overhang, an accent over a capital) takes the glyph ([#969](https://github.com/laudebugs/laminapdf/issues/969), E12 plan §3.1). Split out of E12c, whose removal stays gated until it lands: [E12o](E12o-ungate-and-sdk.md) depends on it.

## Context

- [E12 feature plan §3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go) ("As built in E12b", the ink box)
- `crates/laminapdf-text/src/extract/font/simple.rs` (`ink`, filled for Type 3 only) and `extract/mod.rs` (`ink_box`)

## Scope

**In scope**

- Embedded TrueType, OpenType and CFF programs: glyph bounds through skrifa, code → GID as the renderer maps them per font kind
- The standard 14 fonts not embedded: each glyph's AFM `B` box, added to `tools/std14-gen`'s tables (watch the WebAssembly size budget)
- Type 0 fonts with an embedded CIDFont

**Out of scope** (and which todo covers it)

- Type 3 glyphs: done in E12b

## Tasks

- [ ] skrifa bounds for embedded programs
- [ ] AFM boxes for the standard 14
- [ ] A selection test per font kind where only the ink meets a mark
- [ ] From E12c: `fixtures/redaction/text-type0.pdf` (an embedded Identity-H font with `ToUnicode`) and its apply test

## Acceptance criteria

- [ ] An italic glyph whose ink reaches past its advance into a mark is taken; one whose ink doesn't is not
- [ ] The base WebAssembly module stays within its size budget, or the budget change is recorded

## Post-merge checks

None.

## Tests

- Unit tests per font kind; the redaction selection fixtures

## Docs to update

- [E12 feature plan §3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go): the "As built" note

## Risks and open questions

- The AFM tables' size in the base module

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
