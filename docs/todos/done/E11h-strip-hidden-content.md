# E11h — Strip hidden layers and off-page content

| Field | Value |
| --- | --- |
| ID | `E11h` |
| Status | `ongoing` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7c](../done/E7c-content-ir.md), [E11d](../done/E11d-sanitiser.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0022](../../decisions/0022-content-stream-editing.md) |
| Branch | `feat/e11h-strip-hidden-content` |
| PR title | `feat(ops): strip hidden layers and off-page content` |
| Size | L (400–800) |
| PR | — |

## Goal

The fifth strip op, split out of [E11d](../done/E11d-sanitiser.md) as the [E11 plan §7](../../plans/editor/e11-security-and-sanitisation.md#7-todos) watch item allows: `StripHiddenContent` removes content in optional-content groups that are off, content wholly outside the page's CropBox, and the group dictionaries left empty, and `Sanitise` gains the `hidden-content` category. It edits content streams, which the other four strip ops never do, and it needs glyph widths to place text, which only the `content-edit` build has: that is why it ships on its own.

## Context

- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.3 (the op, "Hidden content needs the IR"), §8 (`hidden-everything.pdf` gains an off layer and off-page content) and §9 (text extraction before and after is equal where the page isn't hidden)
- [E11d](../done/E11d-sanitiser.md): `Sanitise`, `SanitiseCategory`, `SanitiseReport` and the post-removal scan this op joins (`crates/laminapdf-ops/src/sanitise/`)
- [E7c](../done/E7c-content-ir.md): `laminapdf_content::ContentOps`, its marked sequences and object boxes
- ISO 32000-2 §8.11 (optional content: groups, membership dictionaries and their `/P` policies, `/D /OFF`, `/Configs`), §14.11.2 (page boxes)

## Scope

**In scope**

- `StripHiddenContent` (class `Document`, `requires_rewrite`): marked content `BDC /OC` whose group or membership dictionary is off in the default configuration, `Do` of an XObject whose `/OC` is off, annotations whose `/OC` is off, objects wholly outside the CropBox; then the off groups out of `/OCProperties` (`/OCGs`, `/D /OFF`, `/Order`, `/RBGroups`, `/Locked`, `/AS`, `/Configs`). Text stays text, nothing is flattened to an image.
- Hidden text by three of the flags `laminapdf reveal` counts: low-contrast, tiny and covered runs go, as off layers and off-page content do. Invisible text (render mode 3) never goes, so OCR text layers survive; what isn't removed (invisible and clipped text, and unapplied redactions, #907) is listed in the report as kept. Decided by the owner ([#908](https://github.com/laudebugs/laminapdf/issues/908)).
- `SanitiseCategory::HiddenContent` (`hidden-content` on the wire) and its section of `SanitiseReport`
- Fixtures: off-page text, low-contrast, tiny, covered and invisible text, an off layer with an image, and a form XObject drawn on two pages with an off-layer run inside it; `hidden-everything.pdf` (`tools/fixtures/sanitise.py`) regenerated with them, so E11d's hidden-content acceptance is checked for real
- The SDK surface, the frozen sample and the capability row `G.13` → `write` (core, pdf)

**Out of scope** (and which todo covers it)

- Removing invisible (render mode 3) text: never, so OCR text layers survive ([#908](https://github.com/laudebugs/laminapdf/issues/908))
- The dialog: [E11g](../ready/E11g-sanitise-dialog-and-report.md)

## Tasks

- [ ] The op over page content and form XObjects (each owner edited once, bounded), with the report items
- [ ] The off-group clean-up in `/OCProperties`
- [ ] The scan's `hidden-content` check (both of E11d's scans: the disclosure one and the one over what the save writes)
- [ ] `SanitiseCategory::HiddenContent` in `Sanitise::all()`; drop the `hidden-content-kept` warning when the category runs, and report what stays (invisible and clipped runs, unapplied redactions) as items or counts in the report's kept section, which is category-level today
- [ ] The SDK: `"hidden-content"` in `transaction.ts`'s `EVERY_CATEGORY`, and `packages/sdk/test/sanitise.test.ts`'s unknown-category test moved to another name
- [ ] The frozen sample (`fixtures/ops/v1/strip-hidden-content.json`, and `sanitise.json` with the category), the capability row `G.13` and the docs (the guide's "Remove what a file hides")
- [ ] Gating: off-page and hidden-text detection need glyph widths (`laminapdf-text`, the `content-edit` feature, off in the WebAssembly base module). Decide whether the op is behind `content-edit` (then `Sanitise::all()` takes the category only in builds that have it, and the SDK loads the text module for it) or whether the base build gets a width-free fallback
- [ ] Fixtures and tests

## Acceptance criteria

- [ ] After `Sanitise(all)`, `laminapdf reveal --fail-on hidden-content` exits 0 on the fixtures, apart from the invisible and clipped text and the unapplied redactions (#907) the report lists as kept
- [ ] Text extraction before and after is equal on every page outside the removed content
- [ ] `would_violate` is a conflict on every signed fixture; apply then undo leaves the next save byte-identical

## Post-merge checks

None.

## Tests

- Unit and integration tests in `crates/laminapdf-ops/tests/sanitise.rs`; the end-to-end leak scan in `crates/laminapdf/tests/sanitise.rs`

## Docs to update

- [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation), the E11 plan's §2.3 and §7
- `docs/capabilities/manifest.toml` (`G.13`)

## Risks and open questions

- **Which hidden text counts?** Decided by the owner ([#908](https://github.com/laudebugs/laminapdf/issues/908)): off layers, off-page content, low-contrast, tiny and covered text go; invisible text stays, since OCR'd scans draw their whole text layer invisible. `reveal --fail-on hidden-content` can therefore still exit 6 on a file with invisible or clipped text or unapplied redactions (#907, which `reveal` counts under hidden content), which the report lists as kept.
- Form XObjects shared between pages with different layers on: edit a copy per page or leave the shared form and report it.

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
