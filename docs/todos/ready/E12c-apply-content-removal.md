# E12c — Apply redactions: remove text under the marks

| Field | Value |
| --- | --- |
| ID | `E12c` |
| Status | `ready` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7c](../done/E7c-content-ir.md), [E7e](../done/E7e-text-runs-and-inline-edit.md), [E11h](../done/E11h-strip-hidden-content.md), [E12b](./E12b-mark-and-review.md) |
| ADRs | Uses ADR 0022; Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e12c-apply-content-removal` |
| PR title | `feat(redact): remove text under redaction marks` |
| Size | L (400–800) |
| PR | — |

## Goal

The first part of `ApplyRedactions`, behind a gate: turn the accepted marks into areas, remove every glyph whose box meets an area (invisible, white and Type 3 text included), write the text after each removed stretch so its position doesn't encode the removed width (E12 plan §3.2), copy Form XObjects per use so a mark on one page leaves the others alone, draw the overlay as new content and remove the applied marks.

## Context

- **Design (Paper):** [G10 Apply redactions and verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E12 feature plan §2](../../plans/editor/e12-redaction.md#2-the-operations) (the payload `{ marks, terms }`, class `Document`, barrier, `requires_rewrite`) and [§3](../../plans/editor/e12-redaction.md#3-removing-content-under-a-mark) (§3.1 which glyphs go, §3.2 the placeholder, §3.3 forms and the overlay)
- [#966](https://github.com/laudebugs/laminapdf/issues/966): fixed placeholder advance or absolute repositioning; proposed, pending owner decision. Build the fixed advance (the plan's safe option) unless the owner has decided otherwise by the time this starts
- [#926](https://github.com/laudebugs/laminapdf/issues/926): the hidden-content strip's covered text follows the placeholder
- [04 §10.1](../../research/pdf/04-interactive-security.md#101-drawing-a-black-box-is-not-redaction) (Bland et al. glyph-position leaks), [04 §10.2](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do)
- ADR 0022 §3 (copy on write) and §8 (what E12 builds on); E11h's `ContentOps::remove_content` and `laminapdf_extract::hidden_glyphs`

## Scope

**In scope**

- `Op::ApplyRedactions { marks: Vec<AnnotId>, terms: Vec<String> }` (class `Document`, barrier, `requires_rewrite = true`), failing with `redaction-mark-missing` for a mark that is gone or isn't a `Redact` annotation; `terms` are carried for E12d
- Areas from marks in page space (rotation, `/UserUnit`, ADR 0027)
- Glyph selection: any positive-area intersection of the glyph box (descent to ascent, widened to the font bounding box) with an area, whatever the visibility (plan §3.1); a run the IR can't edit glyph by glyph loses every glyph on the mark's line in that text object; a page that can't be parsed fails with `redaction-incomplete`
- The placeholder (plan §3.2): text marks redrawn 2 em wide, area marks' gaps ending at the far edge plus 0.25 em, following glyphs in the same text object on the same line moved through new absolute `Tm`s; no `TJ` number, `Tc`, `Tw` or kerning spans a gap
- `/ActualText`, `/Alt` and `/E` of marked content holding removed glyphs cleared (`Removal::cleared`)
- Form XObject copy on write per use, with a fresh resource name
- Overlay drawing: fill box and `/OverlayText` (Helvetica, `/Repeat`), tagged as an `Artifact`; applied marks removed, rejected and unreviewed ones kept
- `StripHiddenContent` uses the placeholder for covered glyphs ([#926](https://github.com/laudebugs/laminapdf/issues/926)) when #966 keeps the fixed advance
- **Gate:** `ApplyRedactions` is partial after this PR (paths, images, other layers, fonts, tags and the check come in E12g, E12d, E12h and E12i), so it must not be usable as "redaction" yet. The `Op::ApplyRedactions` variant and its engine sit behind the off-by-default cargo feature `unstable-redaction` in `laminapdf-ops`/`laminapdf-content`; without it the variant does not exist, so `{"op":"applyRedactions"}` fails to deserialise as an unknown op (ADR 0006 §1). `laminapdf`, `laminapdf-wasm`/`@laminapdf/sdk`, the web and desktop apps are built without the feature, so the op is not in the public Rust or TS API, the JSON schema or the UI. Only these crates' tests (and those of E12g, E12d and E12h) enable it. [E12i](E12i-verify-and-ungate.md) removes the gate

**Out of scope** (and which todo covers it)

- Paths, images, shadings, patterns, resource pruning: [E12g](E12g-paths-images-shadings.md)
- Annotations, fields, metadata, navigation, attachments, scripts, thumbnails: [E12d](E12d-scrub-and-rewrite.md)
- Fonts and the structure tree: [E12h](E12h-fonts-and-tags.md)
- The verification check, the rewrite, ungating: [E12i](E12i-verify-and-ungate.md)
- Hidden text inside forms for the sanitiser ([#927](https://github.com/laudebugs/laminapdf/issues/927)): a follow-up on this PR's copy on write if the owner chooses it

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction (in part, gated)
- **Crates and packages:** `laminapdf-content`, `laminapdf-ops`
- **`Op` variants:** `ApplyRedactions` (barrier, requires rewrite)
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** identical; very large files may be routed to desktop (web `Limits`)
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none; `G.06` stays `unsupported` until E12i (core, `pdf`) and E12j (web, desktop)

## Tasks

- [ ] Op, payload, areas from marks
- [ ] Glyph selection and removal
- [ ] Placeholder and line re-layout
- [ ] Form XObject copy on write
- [ ] Overlay and mark removal
- [ ] `StripHiddenContent`'s covered glyphs (#926)
- [ ] `unstable-redaction` feature gate in `laminapdf-ops`/`laminapdf-content`; CI builds the default feature set and checks the op is absent
- [ ] Fixtures: the plan §9 text set

## Acceptance criteria

- [ ] Property tests: for every new op, before save, undo restores the snapshot and the next save is byte-identical to the previous one (ADR 0006 §3); redo re-applies the same bytes
- [ ] Text under areas is absent from the content streams (a token scan of every decoded content stream for the removed codes), invisible, white and Type 3 text included
- [ ] `width-a.pdf` and `width-b.pdf`, which differ only in the redacted name's width, save to identical bytes
- [ ] A mark on one page of `form-shared.pdf` leaves the form as drawn on the other page unchanged
- [ ] Gate holds: with default features, `applyRedactions` JSON is rejected as an unknown op, `laminapdf` and the generated `@laminapdf/sdk` types contain no `ApplyRedactions` (a test greps the generated `.d.ts`), and the web/desktop builds expose no apply action
- [ ] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7) is deliberately deferred: the op is exposed in `laminapdf` and `@laminapdf/sdk`, with docs, example and frozen `fixtures/ops/v1/` sample, in [E12i](E12i-verify-and-ungate.md) when the gate is removed; no v1 sample is frozen for a gated op
- [ ] Behind the feature, `ApplyRedactions` reports class `Document` and `requires_rewrite = true`; a test runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts `Conflict` on each ([ADR 0007](../../decisions/0007-save-planner.md) §2)

## Post-merge checks

None.

## Tests

- Unit and fixture tests per content kind; golden outputs of the text fixtures
- Fuzz: a new `redact` target (random marks on every fuzz seed: no panic, no glyph left in an area); its `fixtures/regressions/redact` folder joins `laminapdf-model`'s guard list
- Differential: pdf.js and PDFium extract the same text as lamina outside the marks

## Docs to update

- Security notes: redaction
- [E12 feature plan](../../plans/editor/e12-redaction.md): an "As built" note under §3
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`

## Risks and open questions

- [#966](https://github.com/laudebugs/laminapdf/issues/966) may change §3.2 to absolute repositioning; the line re-layout then shrinks to writing each remaining run with its own `Tm`, and the identical-bytes test becomes "no `TJ` number spans a gap"
- Line grouping comes from E7e; a line it can't find falls back to the whole run (fail closed)

## Definition of done

- [ ] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [ ] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
