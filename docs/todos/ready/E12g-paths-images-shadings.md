# E12g — Apply redactions: cut paths, blank image pixels, remove shadings

| Field | Value |
| --- | --- |
| ID | `E12g` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](./E12c-apply-content-removal.md) |
| ADRs | Uses ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) |
| Branch | `feat/e12g-paths-images-shadings` |
| PR title | `feat(redact): cut paths and blank image pixels under redaction marks` |
| Size | L (400–800) |
| PR | — |

## Goal

The graphics part of `ApplyRedactions`, still behind E12c's `unstable-redaction` gate: cut vector paths at each area instead of hiding them, blank the pixels under each area in the image data itself (soft masks, inline images and shared images too), remove shadings and patterns that could draw a picture, and prune the resources nothing draws any more so the rewrite can't keep them.

## Context

- [E12 feature plan §3.3](../../plans/editor/e12-redaction.md#33-forms-paths-images-shadings): the rules for paths, images, shadings, patterns, Type 3 procedures and unused resources
- [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do): "Masking with a clip is *not* enough"
- E3h's `jpeg-encoder` (workspace dependency); `zune-jpeg` and `hayro-jpeg2000` are already in `Cargo.lock` through `hayro`; `laminapdf-extract`'s `images/codecs.rs` splits a stream at its codec

## Scope

**In scope**

- Path cutting: subpaths with no point inside stay; stroked subpaths split at the edge (lines exactly, Béziers by de Casteljau); filled subpaths inside go, crossing ones flattened within 0.05 pt and clipped as polygons; a subpath over the budget goes whole
- Image blanking: every pixel meeting the area plus one pixel of margin takes the fill, in the image and its `/SMask` or `/Mask`; `/Alternates` and `/OPI` go; DCT through `zune-jpeg` and `jpeg-encoder`, JPX through `hayro-jpeg2000` to Flate, Flate, LZW, CCITT and JBIG2 to Flate; images on another page copied for this use; inline images edited in place; an undecodable image or one over the image limits goes whole and is reported
- Shadings and patterns: types 1 and 4 to 7 and tiling patterns meeting an area go whole; types 2 and 3 stay; Type 3 procedures' images reached only through the removed glyphs
- Unused-resource pruning on every edited owner (fonts, images, forms, patterns, shadings, `ExtGState` soft masks)
- The content-edit WebAssembly module's size after the decoders, recorded against its budget

**Out of scope** (and which todo covers it)

- Text: [E12c](E12c-apply-content-removal.md)
- Fonts' programs and `ToUnicode`: [E12h](E12h-fonts-and-tags.md)
- Ungating: [E12i](E12i-verify-and-ungate.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`; direct dependencies on `zune-jpeg`, `hayro-jpeg2000`, `jpeg-encoder` (licence and advisory checks in the PR)
- **`Op` variants:** `ApplyRedactions` (extended)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical; the decoders join the content-edit WebAssembly module, which Redact mode loads
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Paths
- [ ] Images and codecs
- [ ] Shadings, patterns, Type 3
- [ ] Resource pruning
- [ ] Fixtures: the plan §9 graphics set

## Acceptance criteria

- [ ] Image pixels under areas are blanked: a decode-and-check test per codec, the soft mask included; the shared image keeps its pixels on the other page
- [ ] No path point or control point lies inside an area after applying, and `path-background.pdf`'s fill still draws outside the area
- [ ] `image-undecodable.pdf` loses the whole image and says so; nothing that can't be decoded is ever kept under an area
- [ ] A removed image, form or font is no longer reachable from the page's `/Resources`
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit and fixture tests per content kind; golden outputs of the graphics fixtures
- Round-trip: hayro and PDFium render each area as the fill
- Fuzz: the `redact` target covers paths and images

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.3
- `docs/agents/api-reading-and-editing.md`: the removal of paths and images
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- The decoders grow the content-edit module; if the budget can't take them, they move to a module of their own loaded with Redact mode, and the PR says so
- Re-encoding a large JPEG loses some quality outside the area; the report notes which images were re-encoded

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
