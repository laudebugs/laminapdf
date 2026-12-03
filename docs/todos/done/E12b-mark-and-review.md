# E12b — Mark and review: Redact annotations and preview

| Field | Value |
| --- | --- |
| ID | `E12b` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E4b](./E4b-annotation-model-and-overlay.md), [E5b](./E5b-comment-threads-and-review.md), [E12a](./E12a-redaction-feature-plan.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e12b-mark-and-review` |
| PR title | `feat(redact): mark redactions and preview them` |
| Size | L (400–800) |
| PR | [#968](https://github.com/laudebugs/laminapdf/pull/968) |

## Goal

`redact` mode: mark areas or text selections as Redact annotations (`/QuadPoints` or `/Rect`, `/IC`, `/OverlayText`, `/Repeat`; no `/RO`), review list with accept/reject, and a preview that renders the page as it will look after applying. The preview draws from `redaction_selection()`, the one function that decides which glyphs go (plan §3.1), and E12c removes from the same function, so the two can't disagree.

## Context

- [E12 feature plan §2](../../plans/editor/e12-redaction.md#2-the-operations): the op's payload, the review state through `SetReviewState`, `redaction_marks()`, `redaction_selection()`; [§3.1](../../plans/editor/e12-redaction.md#31-which-glyphs-go) and [§3.2](../../plans/editor/e12-redaction.md#32-where-the-text-after-a-removed-stretch-goes): which glyphs go and how area marks over text are snapped; [§4](../../plans/editor/e12-redaction.md#4-scrubbing-every-other-layer-e12d-e12l): the derived terms; [§6](../../plans/editor/e12-redaction.md#6-saving-and-the-save-constraint): the save rules
- **Design (Paper):** [G08 Redact mode: mark and review](../../design/paper/sign-protect-redact.md#g08-redact-mode-mark-and-review). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [04 §10.2 What true redaction must do](../../research/pdf/04-interactive-security.md#102-what-true-redaction-must-do)

## Scope

**In scope**

- `MarkRedaction { page, area, look, author, nm }` writing one `Redact` annotation (`/QuadPoints` or `/Rect`, `/IC`, `/OverlayText`, `/Repeat`, `/DA`) whose appearance draws the outline only; no `/RO` is written, and the marked text is never copied into `/Contents` (plan §2)
- `AnnotSpecPatch::Redact` so `UpdateAnnot` edits a mark's look; review through E5b's `SetReviewState` (`Accepted`, `Rejected`, `None` = to review); **Delete mark** is `DeleteAnnot`; a mark another tool made shows as "to review"
- `redaction_marks(doc)` (page, area, look, review state, the text under the mark now) in `laminapdf` and `@laminapdf/sdk`
- `redaction_selection(doc, page, areas)`: the glyphs plan §3.1 removes (any positive-area intersection with the glyph's quad joined with its ink box; Type 3 `d1` or drawn box; a partly covered word widened to the whole word; OCR words with 1 pt tolerance), the §3.2 snapped boxes (not for `Tr` 3 text over an image), and the derived terms of §4 (the whole removed stretch per line by default; single words of four characters or more that aren't stopwords offered unticked; NFKC with pinned tables, case-folded)
- Mode and review panel; the review panel shows area marks over text as the snapped 2 em boxes and says why (a G08 deviation recorded in the area document)
- Preview render: accepted marks as solid boxes, exactly `redaction_selection`'s glyphs hidden; the page read-only while previewing
- Comment mode's covered-text notice offers this tool once it exists: [E4f](../done/E4f-annotation-tools-ui.md) shows the notice when an opaque shape hides text, and leaves the offer here

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.06` permanent redaction
- **Crates and packages:** `laminapdf-model`, `laminapdf-ops`, `laminapdf-extract`, `laminapdf-build`, `@laminapdf/ui`
- **`Op` variants:** `MarkRedaction` (class `Annotation`)
- **`SaveConstraint`:** marks alone are annotations (incremental); the status bar says "Saving now keeps the marks only; nothing is removed until you apply" (G08)
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** none. Marking alone is not permanent redaction, so `G.06` stays `unsupported` until it flips to `round-trip`: core and `pdf` in [E12o](../ready/E12o-ungate-and-sdk.md), when `ApplyRedactions` is complete and ungated, web and desktop in [E12j](../ready/E12j-apply-dialog-and-report.md). This PR's UI says "marked for redaction" and offers no apply action

## Tasks

- [x] `MarkRedaction`, `AnnotSpecPatch::Redact`, `redaction_marks()`, the appearance
- [x] `redaction_selection()` and the derived terms
- [x] SDK surface, example, `fixtures/ops/v1/` sample
- [x] Mode
- [x] Panel
- [x] Preview
- [x] E4f's covered-text notice offers **Mark for redaction**

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `MarkRedaction` (`Annotation`): allowed on P3, FieldMDP and approval-only, violation on P1 and P2; on the usage-rights fixtures, allowed only with `/Annots /Create`. The same test checks `UpdateAnnot` on a mark (`/Modify`), `DeleteAnnot` (`/Delete`) and `SetReviewState` (`/Create`)
- [x] `redaction_selection` on the plan §10 text fixtures: every glyph meeting an area, and no other, including `partial-glyph.pdf`, the zero-`/FontBBox` Type 3 font and `text-ocr-misaligned.pdf`
- [x] Marks round-trip: lamina, pdf.js (`fixtures/redaction/pdfjs.json`) and `qpdf --check` read a saved mark; Acrobat's view moved to Post-merge checks

## As built

- Core, SDK and the web reader are done; the desktop half of Redact mode and its WebdriverIO e2e wait on desktop annotations ([#970](https://github.com/laudebugs/laminapdf/issues/970)). Web e2e is Playwright only.
- `RedactArea::Area` is in user space (`UserSpaceRect`), as every annotation op's geometry is; the plan's `RectPt` is amended.
- Per-glyph ink boxes are read for Type 3 fonts only ([#969](https://github.com/laudebugs/laminapdf/issues/969)); stopwords are English only ([#971](https://github.com/laudebugs/laminapdf/issues/971)); the UI's open gaps are [#972](https://github.com/laudebugs/laminapdf/issues/972).
- A saved mark is read by lamina, pdf.js and `qpdf --check`; PDFium and Acrobat haven't been run on it.
- Text marks are judged by the glyph's middle line, area marks by any overlap; whole words follow UAX #29, whose remnants are [#973](https://github.com/laudebugs/laminapdf/issues/973). Both recorded in plan §3.1.
- The PR is larger than the todo's L size (400–800 lines): core, SDK, web UI, tests and fixtures together.

## Post-merge checks

- [ ] Open `fixtures/redaction/saved-mark.pdf` in Acrobat: both marks show as redaction marks (unapplied), the overlay text and fill as set (manual).

## Tests

- Unit: the annotation's keys and appearance, review state, the selection, the `would_violate` table of plan §6
- Round-trip: lamina, pdf.js and PDFium read the mark; `qpdf --check`
- Fuzz: `ops_json` takes the new op
- e2e: Playwright and WebdriverIO: mark text, mark an area, accept, reject, preview

## Docs to update

- User help: redaction
- [full-editor §E12](../../plans/full-editor.md#e12-redaction) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
