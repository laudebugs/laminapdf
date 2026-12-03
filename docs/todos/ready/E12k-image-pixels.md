# E12k — Apply redactions: blank image pixels

| Field | Value |
| --- | --- |
| ID | `E12k` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12g](../ongoing/E12g-draw-graph-and-copy-on-write.md) |
| ADRs | Uses ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) |
| Branch | `feat/e12k-image-pixels` |
| PR title | `feat(redact): blank image pixels under redaction marks` |
| Size | L (400–800) |
| PR | — |

## Goal

The image part of `ApplyRedactions`, behind the `cfg`: blank the pixels under each area in the image data itself, in soft masks and stencil masks too, for XObjects and inline images, and remove whole any image that can't be decoded.

## Context

- [E12 feature plan §3.5](../../plans/editor/e12-redaction.md#35-image-pixels-e12k)
- [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do): "Masking with a clip is *not* enough"
- E3h's `jpeg-encoder` (workspace dependency); `zune-jpeg` and `hayro-jpeg2000` are in `Cargo.lock` through `hayro`; `hayro-ccitt` and `hayro-jbig2` are `laminapdf-extract`'s; `laminapdf-extract`'s `images/codecs.rs` splits a stream at its codec

## Scope

**In scope**

- Every pixel meeting the area plus one pixel of margin takes the fill, in the image and its `/SMask` or `/Mask`; `/Alternates`, `/OPI` and the image's object-level `/Metadata` go
- DCT through `zune-jpeg` and `jpeg-encoder`, re-encoded from pixels only (no APPn segment, EXIF thumbnails included, passes through); JPX through `hayro-jpeg2000`, CCITT through `hayro-ccitt`, JBIG2 through `hayro-jbig2` with its `/JBIG2Globals` (never edited), Flate and LZW: all re-encoded as Flate
- Inline images edited in place; images on another page copied through E12g
- An undecodable image or one over the image limits goes whole and is reported
- Determinism: `zune-jpeg`'s scalar path pinned, or both paths shown to give the same pixels on the fixtures, so native and `wasm32` write the same bytes
- The content-edit WebAssembly module's size after the decoders, recorded against its budget

**Out of scope** (and which todo covers it)

- XMP thumbnails and document XMP: [E12l](E12l-scrub-metadata-attachments.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`; direct dependencies on `zune-jpeg`, `hayro-jpeg2000`, `hayro-ccitt`, `hayro-jbig2`, `jpeg-encoder` (licence and advisory checks in the PR)
- **`Op` variants:** `ApplyRedactions` (extended, behind the `cfg`)
- **`SaveConstraint`:** as E12c
- **Web vs desktop:** identical; the decoders join the content-edit WebAssembly module, which Redact mode loads
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none

## Tasks

- [ ] Pixel blanking and masks
- [ ] Decoders and encoders
- [ ] Undecodable images
- [ ] Fixtures: `image-dct.pdf` (with EXIF), `image-jpx.pdf`, `image-flate-smask.pdf`, `image-ccitt.pdf`, `image-jbig2-globals.pdf`, `image-inline.pdf`, `image-shared.pdf`, `image-undecodable.pdf` (plan §10)

## Acceptance criteria

- [ ] Image pixels under areas are blanked: a decode-and-check test per codec reads the pixels directly, the soft mask included; the shared image keeps its pixels on the other page; the shared JBIG2 globals stream is unchanged
- [ ] No re-encoded JPEG carries an APPn segment
- [ ] `image-undecodable.pdf` loses the whole image and says so; nothing that can't be decoded is ever kept under an area
- [ ] Native and `wasm32` give the same bytes for every image fixture
- [ ] Undo restores the snapshot and the next save is byte-identical (ADR 0006 §3)

## Post-merge checks

None.

## Tests

- Unit and fixture tests per codec; golden outputs; the `redact` fuzz target covers images

## Docs to update

- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.5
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
