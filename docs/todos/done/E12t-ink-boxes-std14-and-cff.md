# E12t — Ink boxes for the standard 14 and the programs the extractor doesn't read yet

| Field | Value |
| --- | --- |
| ID | `E12t` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12p](./E12p-glyph-ink-boxes.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e12t-ink-boxes-std14-and-cff` |
| PR title | `feat(text): ink boxes for the standard 14 and CFF programs` |
| Size | M (200–400) |
| PR | [#1162](https://github.com/laudebugs/laminapdf/pull/1162) |

## Goal

Finish #969: [E12p](../done/E12p-glyph-ink-boxes.md) fills `laminapdf_text::Glyph::ink` for embedded TrueType and OpenType programs, so a mark that meets an italic overhang or an accent takes the glyph. Glyphs in the standard 14 fonts and in programs the extractor doesn't read yet still have none, and E12o ([ungate](../ready/E12o-ungate-and-sdk.md)) must not ship removal with that gap.

## Context

- [E12 feature plan §3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go) ("As built")
- `crates/laminapdf-text/src/extract/font/simple.rs` (`outline_box`), `composite.rs` (`Outlines`), `reader.rs` (`program`, which reads only `/FontFile2` and OpenType `/FontFile3`)
- `tools/std14-gen` and `crates/laminapdf-text/src/std14`: the AFM tables

## Scope

**In scope**

- The standard 14 fonts not embedded: each glyph's AFM `B` box, added to `tools/std14-gen`'s tables (watch the WebAssembly size budget)
- Type 1 (`/FontFile`) and bare CFF (`/FontFile3` `Type1C`, `CIDFontType0C`) programs: bounds through skrifa where it reads them, and the code → glyph mapping through the program's glyph names or charset
- From E12c: `fixtures/redaction/text-type0.pdf` (an embedded Identity-H font with `ToUnicode`) and its apply test

**Out of scope** (and which todo covers it)

- Embedded TrueType and OpenType: done in [E12p](../done/E12p-glyph-ink-boxes.md)

## Tasks

- [x] AFM boxes for the standard 14 (`tools/std14-gen` keeps each glyph's `B` box; `Standard14::glyph_box`)
- [x] Programs the extractor doesn't read yet (`extract/font/program.rs`: read-fonts' Type 1 and CFF readers, already in the graph under skrifa; a `CIDFontType0` with an OpenType program is read too, through its CFF's charset)
- [x] A selection test per font kind where only the ink meets a mark (embedded TrueType too, moved from E12p): `crates/laminapdf-ops/tests/redaction_ink.rs` over `text-ink.pdf` and `text-type0.pdf`; the extraction side in `crates/laminapdf-text/tests/ink.rs`
- [x] `text-type0.pdf` and its apply test

## Acceptance criteria

- [x] An italic glyph whose ink reaches past its advance into a mark is taken, and one whose ink doesn't is not, for each font kind above
- [x] The base WebAssembly module stays within its size budget, or the budget change is recorded (base stays within; extract and text raised, ADR 0016 amendment)

## Post-merge checks

None.

## Tests

- Unit tests per font kind; the redaction selection fixtures

## Docs to update

- [E12 feature plan §3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go): the "As built" note

## Risks and open questions

- The standard 14's tables grow the WebAssembly module by one box per glyph, about 4 numbers for each of around 1,400 glyphs.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked
