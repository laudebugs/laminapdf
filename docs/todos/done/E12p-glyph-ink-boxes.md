# E12p — Per-glyph ink boxes for outline fonts

| Field | Value |
| --- | --- |
| ID | `E12p` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](./E12c-apply-content-removal.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e12p-glyph-ink-boxes` |
| PR title | `feat(text): per-glyph ink boxes for outline fonts` |
| Size | M (200–400) |
| PR | [#1018](https://github.com/laudebugs/laminapdf/pull/1018) |

## Goal

Fill `laminapdf_text::Glyph::ink` for TrueType, CFF and Type 1 glyphs, not only Type 3, so a mark that meets a glyph's ink (an italic overhang, an accent over a capital) takes the glyph ([#969](https://github.com/laudebugs/laminapdf/issues/969), E12 plan §3.1). Split out of E12c, whose removal stays gated until it lands: [E12o](../ready/E12o-ungate-and-sdk.md) depends on it.

## Context

- [E12 feature plan §3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go) ("As built in E12b", the ink box)
- `crates/laminapdf-text/src/extract/font/simple.rs` (`ink`, filled for Type 3 only) and `extract/mod.rs` (`ink_box`)

## Scope

**In scope**

- Embedded TrueType and OpenType programs in simple fonts, and an embedded CIDFontType2 in Type 0 fonts: glyph bounds through skrifa, code → GID as the extractor already maps them for text (the `cmap` for a simple font, `/CIDToGIDMap` or the identity for a CID)

**Out of scope** (and which todo covers it)

- Type 3 glyphs: done in E12b
- The standard 14 fonts not embedded (AFM `B` boxes), and programs the extractor doesn't read yet (Type 1 `/FontFile`, bare CFF `/FontFile3`, CIDFontType0): [E12t](../ongoing/E12t-ink-boxes-std14-and-cff.md)

## Tasks

- [x] skrifa bounds for embedded programs (`outline_box` in `extract/font/simple.rs`; Type 0 reads them when a glyph is shown, since an identity map has a glyph for every CID)
- [x] A test per font kind where the ink reaches past the advance box (`extract_fonts.rs`)
- [x] AFM boxes for the standard 14, and the From-E12c `text-type0.pdf` fixture with its apply test: moved to [E12t](../ongoing/E12t-ink-boxes-std14-and-cff.md)

## Acceptance criteria

- [x] A glyph whose ink reaches past its advance box (Noto Sans `f` on the right, `j` on the left) has an `ink` box that does, and every embedded letter has one. The selection taking a glyph whose `ink` meets a mark is covered by `redaction_selection`'s unit tests with a given `ink`; a selection test over an embedded font moves to E12t.
- [x] The base WebAssembly module stays within its size budget, or the budget change is recorded (CI's size job checks it)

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
