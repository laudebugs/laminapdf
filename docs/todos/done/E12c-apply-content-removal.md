# E12c — Apply redactions: remove text under the marks

| Field | Value |
| --- | --- |
| ID | `E12c` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7c](./E7c-content-ir.md), [E7e](./E7e-text-runs-and-inline-edit.md), [E11h](./E11h-strip-hidden-content.md), [E12b](./E12b-mark-and-review.md) |
| ADRs | Uses ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e12c-apply-content-removal` |
| PR title | `feat(redact): remove text under redaction marks` |
| Size | L (400–800) |
| PR | [#982](https://github.com/laudebugs/laminapdf/pull/982) |

## Goal

The first part of `ApplyRedactions`, behind a compiler `cfg`: turn the accepted marks into areas, remove the glyphs `redaction_selection` (E12b) names on the page's own content, write the rest of each visual line so no position encodes the removed width (E12 plan §3.2), draw the overlay as a content stream of its own, and remove the applied marks.

## Context

- **Design (Paper):** [G10 Apply redactions and verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E12 feature plan §2](../../plans/editor/e12-redaction.md#2-the-operations) (the payload `{ marks, terms }`, class `Document`, barrier, `requires_rewrite`), [§3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go), [§3.2](../../plans/editor/e12-redaction.md#32-where-the-text-after-a-removed-stretch-goes), [§3.7](../../plans/editor/e12-redaction.md#37-the-overlay) and [§7](../../plans/editor/e12-redaction.md#7-crate-and-package-changes) (the `cfg` gate)
- [#966](https://github.com/laudebugs/laminapdf/issues/966): the owner decided on 2026-12-03 for the fixed placeholder advance, with no opt-out
- [#926](https://github.com/laudebugs/laminapdf/issues/926): the hidden-content strip's covered text follows the placeholder; split out to [E12q](../ready/E12q-strip-covered-placeholder.md), which closes it
- [04 §10.1](../../research/pdf/04-interactive-security.md#101-drawing-a-black-box-is-not-redaction) (Bland et al. glyph-position leaks), [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do)
- E11h's `ContentOps::remove_content`; E7e's line grouping

## Scope

**In scope**

- `Op::ApplyRedactions { marks: Vec<AnnotId>, terms: Vec<String> }` (class `Document`, barrier, `requires_rewrite = true`), failing with `redaction-mark-missing` for a mark that is gone or isn't a `Redact` annotation; `terms` are carried for E12d and E12l
- Areas from marks in page space (rotation, `/UserUnit`, ADR 0027)
- Removing `redaction_selection`'s glyphs from the page's own content streams; a run the IR can't split loses every glyph on the mark's line in that text object; a page that can't be parsed fails with `redaction-incomplete`; `BX … EX` unknown operators on an edited page dropped
- The placeholder (plan §3.2): each removed stretch a 2 em gap and box; area marks over text snapped per line (not `Tr` 3 text over an image); every glyph after the stretch in writing order on the same visual line, across text objects up to a column or tab gap wider than 2 em, moved through new absolute `Tm`s; centred and right-aligned (in right-to-left text, left-aligned) lines re-anchored at their far edge; `Tw` and `Tc` reset on each line that lost glyphs; no `TJ` number, `Tc`, `Tw` or kerning spans a gap
- `/ActualText`, `/Alt` and `/E` of marked content holding removed glyphs cleared (`Removal::cleared`)
- The overlay as its own content stream appended to `/Contents`, tagged as an `Artifact`: fill box and `/OverlayText` (Helvetica, `/Repeat`); another tool's `/RO` ignored and reported; applied marks removed, rejected and unreviewed ones kept
- `StripHiddenContent` uses the placeholder for covered glyphs ([#926](https://github.com/laudebugs/laminapdf/issues/926)); off-layer, low-contrast and tiny text keeps the exact advance. Moved to [E12q](../ready/E12q-strip-covered-placeholder.md)
- **Gate:** `ApplyRedactions` is partial after this PR and safe only because it is gated: it fails closed for marks reaching into forms, but leaves patterns, annotation appearances, soft masks, paths and images under a mark in place until E12g, E12h and E12k, and the other layers until E12d, E12l and E12m. The variant and its engine sit behind `#[cfg(laminapdf_unstable_redaction)]` in `laminapdf-ops` and `laminapdf-content`, a compiler flag set only through `RUSTFLAGS="--cfg laminapdf_unstable_redaction"` (as tokio's `tokio_unstable`), never a Cargo feature: `--all-features` in CI and `cargo xtask since`, docs.rs and dependent crates can't reach it. The workspace's `[lints.rust] unexpected_cfgs` declares the name. Without it the variant does not exist, so `{"op":"applyRedactions"}` fails to deserialise as an unknown op (ADR 0006 §1). [E12o](../ready/E12o-ungate-and-sdk.md) removes the `cfg`
- **CI:** a dedicated step in the fast lane builds, runs clippy on (native and `wasm32`) and tests `laminapdf-content` and `laminapdf-ops` with that `RUSTFLAGS`, in its own target directory so the flag doesn't invalidate the shared cache

**Out of scope** (and which todo covers it)

- Forms, patterns, Type 3 procedures and appearances on the draw path (copy on write, pruning): [E12g](../ongoing/E12g-draw-graph-and-copy-on-write.md); until then a mark whose area reaches into a Form XObject fails with `redaction-incomplete` (fail closed)
- Paths and shadings: [E12h](../ready/E12h-paths-shadings-patterns.md); images: [E12k](../ready/E12k-image-pixels.md)
- Annotations, fields, actions, scripts: [E12d](../ready/E12d-scrub-annotations-fields-actions.md); metadata and attachments: [E12l](../ready/E12l-scrub-metadata-attachments.md)
- Fonts and the structure tree: [E12m](../ready/E12m-fonts-and-tags.md)
- The verification check: [E12i](../ready/E12i-verify-and-report.md); the save and the rewrite: [E12n](../ready/E12n-save-scan-and-rewrite.md); ungating: [E12o](../ready/E12o-ungate-and-sdk.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`, the workspace `Cargo.toml` lints, the CI workflow
- **`Op` variants:** `ApplyRedactions` (barrier, requires rewrite)
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** identical; very large files may be routed to desktop (web `Limits`)
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none; `G.06` stays `unsupported` until E12o (core, `pdf`) and E12j (web, desktop)

## Tasks

- [x] Op, payload, areas from marks
- [x] Glyph removal on page content
- [x] Placeholder and line re-layout across text objects; ragged justified lines; snapped area marks
- [x] Overlay stream and mark removal
- [ ] `StripHiddenContent`'s covered glyphs (#926): split out to [E12q](../ready/E12q-strip-covered-placeholder.md), since the sanitiser ships and the layout it needs is gated here
- [x] The `cfg` gate, its lint declaration and its CI step
- [x] Fixtures: the plan §10 text set (width pairs, justified, split `BT`, `Td` words, centred, right, right to left, columns, white, `BX … EX`; area marks on the width pairs; E12b's line, Type 3 and OCR files reused). Not written: `text-short-terms` (E12d's), `text-type0` (an embedded Identity-H font)
- [ ] Per-glyph ink boxes for outline fonts in `Glyph::ink` before any removal ships ([#969](https://github.com/laudebugs/laminapdf/issues/969)): split out to [E12p](../ready/E12p-glyph-ink-boxes.md), which [E12o](../ready/E12o-ungate-and-sdk.md) now waits for, so no removal ships without it
- [x] The word-boundary decision ([#973](https://github.com/laudebugs/laminapdf/issues/973)): the most leak-resistant option, whole whitespace tokens, built behind the `cfg` only (the shipped preview keeps UAX #29) and marked proposed, pending the owner's decision
- [x] Refuse a page whose selection warns `UnreadableText` (`redaction-incomplete`, plan §3.1)

## Acceptance criteria

- [ ] Property tests: undo restores the snapshot and the next save is byte-identical, redo the same bytes (ADR 0006 §3). Not earned here: an example test checks that undo restores the overlay snapshot and redo the same one; the byte-identical save property moved to [E12n](../ready/E12n-save-scan-and-rewrite.md)
- [x] Text under areas is absent from the page content streams (a token scan of every decoded content stream for the removed codes), invisible, white and Type 3 text included
- [x] `width-a.pdf` and `width-b.pdf` (standard 14 fonts, not embedded), which differ only in the redacted name's width, give identical content streams for both a text mark and an area mark; E12n extends the test to the whole file with a fixed entropy seed
- [x] On `text-justified.pdf` and `text-split-bt.pdf` the affected line carries no `Tw` or `Tc`, and every glyph after the gap sits at the same position in both width variants; on `text-centred.pdf`, `text-right.pdf` and `text-rtl.pdf` neither end of the line differs between width variants; on `text-columns.pdf` the next column doesn't move (each pair is two files, `-a` and `-b`, whose whole content must match)
- [ ] Gate holds: without the `cfg`, `applyRedactions` JSON is rejected as an unknown op; `cargo build --all-features` of the workspace has no `ApplyRedactions` (`check since` fails on it in any published crate's rustdoc JSON); the built modules' `.d.ts` have none (the wasm smoke test greps them); the web and desktop builds expose no apply action. Left unticked until CI runs the `.d.ts` grep
- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7) is deliberately deferred: the op is exposed in `laminapdf` and `@laminapdf/sdk`, with docs, example and frozen `fixtures/ops/v1/` sample, in [E12o](../ready/E12o-ungate-and-sdk.md) when the gate is removed; no v1 sample is frozen for a gated op
- [x] Behind the `cfg`, `ApplyRedactions` reports class `Document` and `requires_rewrite = true`; a test runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock, usage rights) and asserts `Conflict` on each ([ADR 0007](../../decisions/0007-save-planner.md) §2)

## Post-merge checks

None.

## Tests

- Unit and fixture tests per case of plan §3.1 and §3.2; golden outputs of the text fixtures
- Fuzz and differential below: split out to [E12r](../ready/E12r-redact-fuzz-and-differential.md); a corpus sweep (`every_corpus_file_is_redacted_or_refused`) stands in until then
- Fuzz: a new `redact` target (random marks on every fuzz seed), built with the `cfg`; its oracle is a token scan for removed codes here, and the full `verify_redactions` plus a marker scan once E12i lands; its `fixtures/regressions/redact` folder joins `laminapdf-model`'s guard list
- Differential: pdf.js and PDFium extract the same text as lamina outside the marks

## Docs to update

- Security notes: redaction
- `docs/agents/commands.md`: the `cfg` and its CI step
- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3.2
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- A line E7e's grouping can't find falls back to the whole run on that line (fail closed)
- E12c is one of the two todos most likely to pass the budget (plan §9); if it does, the alignment and column rules split out as a todo of their own before E12g

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
