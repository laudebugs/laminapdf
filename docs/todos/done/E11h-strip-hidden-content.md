# E11h — Strip hidden layers and off-page content

| Field | Value |
| --- | --- |
| ID | `E11h` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E7c](./E7c-content-ir.md), [E11d](./E11d-sanitiser.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md), [0022](../../decisions/0022-content-stream-editing.md) |
| Branch | `feat/e11h-strip-hidden-content` |
| PR title | `feat(ops): strip hidden layers and off-page content` |
| Size | L (400–800) |
| PR | [#922](https://github.com/laudebugs/laminapdf/pull/922) |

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
- The dialog: [E11g](../done/E11g-sanitise-dialog-and-report.md)

## Tasks

- [x] The op over page content and form XObjects (each owner edited once, bounded), with the report items
- [x] The off-group clean-up in `/OCProperties`
- [x] The scan's `hidden-content` check (both of E11d's scans: the disclosure one and the one over what the save writes). As built, hidden content has a check of its own in place of both (`hidden::residue`, see As built), since neither E11d scan reads content streams
- [x] `SanitiseCategory::HiddenContent` in `Sanitise::all()`; drop the `hidden-content-kept` warning when the category runs, and report what stays (invisible and clipped runs, unapplied redactions) as items or counts in the report's kept section, which is category-level today
- [x] The SDK: `"hidden-content"` in `transaction.ts`'s `EVERY_CATEGORY`, and `packages/sdk/test/sanitise.test.ts`'s unknown-category test moved to another name
- [x] The frozen sample (`fixtures/ops/v1/strip-hidden-content.json`, and `sanitise.json` with the category), the capability row `G.13` and the docs (the guide's "Remove what a file hides")
- [x] Gating: off-page and hidden-text detection need glyph widths (`laminapdf-text`, the `content-edit` feature, off in the WebAssembly base module). Decide whether the op is behind `content-edit` (then `Sanitise::all()` takes the category only in builds that have it, and the SDK loads the text module for it) or whether the base build gets a width-free fallback
- [x] Fixtures and tests

## Acceptance criteria

- [x] After `Sanitise(all)`, `laminapdf reveal --fail-on hidden-content` exits 0 on the fixtures, apart from the invisible and clipped text and the unapplied redactions (#907) the report lists as kept
- [x] Text extraction before and after is equal on every page outside the removed content
- [x] `would_violate` is a conflict on every signed fixture; apply then undo leaves the next save byte-identical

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

## As built

- **Gating: behind `content-edit`.** `StripHiddenContent` exists only in builds with content editing (the façade's default and the extract and text WebAssembly modules; the CLI has no sanitise command yet). `SanitiseCategory::HiddenContent` is in every build, so the modules' TypeScript types stay supersets of the base module's: a build without content editing lists it as kept and warns `hidden-content-kept`. No width-free fallback: off-page and hidden text need the glyphs' boxes, and a fallback that guessed would either miss hidden text or remove visible text. The SDK doesn't load a module itself: `doc.sanitise()` (and `tx.sanitise()`) take the category when the document was opened in the extract or text module, and naming `"hidden-content"` in the base module throws `extract-module-not-loaded`. The `hidden-content-kept` warning now appears only in builds without content editing (its `unsupported` kind still fits).
- **What goes**, per the owner's decision ([#908](https://github.com/laudebugs/laminapdf/issues/908)): marked content in an off group (`BDC /OC`), a `Do` of an XObject whose `/OC` is off, an annotation whose `/OC` is off, any page-content object whose box lies wholly outside the CropBox, and the glyphs `laminapdf-extract`'s flags call low contrast, tiny or covered. Text is judged glyph by glyph (`laminapdf_extract::hidden_glyphs`, the same flags `reveal` reports, read in the same walk as the IR's recorder). A glyph that goes becomes a `TJ` gap as wide as its advance, so the rest of the line stays where it was; the gap keeps the removed text's width (fine for hidden content; redaction uses a fixed placeholder advance instead, [#966](https://github.com/laudebugs/laminapdf/issues/966), ADR 0022 §8). Invisible text goes only with an off layer or an off-page object, never by its own flag.
- **Optional content** is decided by a new evaluator in `laminapdf-model` (`OptionalContent::visibility` → `Visibility::{Visible, Hidden, Unknown}`): `/VE` first (Kleene logic over `And`, `Or`, `Not`, at most 1,024 items and 32 levels), else `/OCGs` under `/P`; a group outside the configuration's `/Intent`, one `/OCGs` doesn't list, a policy or operator no standard defines, or a name `/Properties` lacks is undecided, and its content stays and is listed (fail closed). A group a usage application (`/AS`) names, or one both `/ON` and `/OFF` list, is undecided too (review round 1). `optional_content_off` goes through it, so the builder's page copy now honours `/VE` too.
- **Shared forms are edited in place**, not copied per page: a group's state belongs to the document, so a form drawn on two pages loses the same run on both (tested on `only-hidden.pdf`). Hidden *text* inside a form stays and is listed (`hidden-text-in-form`): its flags depend on where the form is drawn.
- **One pass per owner.** `ContentOps::remove_content` applies every removal of a page or form in one pass over its operators (`splice_many`; `splice` now delegates to it), so the work is linear; `PageTags::untag` groups MCIDs in a map for the same reason. A counted test checks that twice the objects take about twice the budget's steps.
- **What stays is listed** in `SanitiseReport::hidden_kept` (`KeptItem { kind, object, index, count }`): invisible and clipped runs, unapplied redactions, undecided layers, content that clips or whose glyphs can't be measured (a direct or unreadable font, vertical text, size 0), widgets in off groups, hidden text in forms, text under annotations, text under a blend mode, content near the page's edge, unreadable content, and off groups still named by something kept (`layer-in-use`), which stay off. A clip inside an off layer keeps the layer's marked content around it.
- **The check** (`hidden::residue`) replaces both of E11d's scans for this category, since neither reads content streams: it re-plans every page and form against the configuration as it was before the removals and also counts any off group the document still reaches or still turns off, but for the kept ones.
- **Fixtures.** `only-hidden.pdf` (two pages: an off layer with text and an image, off-page, white, tiny and covered text, a form drawn on both pages with an off-layer run, invisible OCR text), folded into `hidden-everything.pdf`; marker `SENTINEL-HIDDEN-7f3a`, kept OCR text `LAMINA-OCR-7f3a`. `reveal` after `Sanitise(all)` finds only that invisible text.
- **Review round 1 (security and spec).** What an off layer holds outside every object goes too: a show outside a text object, a marked point with its property list, a painting operator whose path began before the layer (written as `n`), through `Removal::operators`. A marked-content sequence left with nothing that draws goes with its property list (`/ActualText`, `/Alt`, `/E`), and a structure element whose MCID lost content loses its replacement text (`alternate-text`). Text under an annotation's appearance (a comment's box, an unapplied redaction) isn't treated as covered by the strip, which lists it (`covered-by-annotation`); `reveal` still counts it as covered, unchanged. Groups a usage application (`/AS`) names, and groups in both `/ON` and `/OFF`, are undecided. A page is planned and written up to three times, so white text over a box in an off layer goes once the box has (in place of making extraction's backdrops skip optional content, which would remove white text over boxes in layers that are on). Off-page judgement allows for the ink's reach (a stroke's half width at the larger axis scale times the miter limit, a text object's em, a form's own size), and what lies outside by its box alone but within reach stays (`near-page-edge`). A form's resources aren't pruned when a form or Type 3 font it draws borrows them. An annotation whose shown appearance is in an off layer goes; an unapplied redaction never does. The interpreter's operators and the glyphs are charged to the shared budget after each page (a page's own work is bounded by the reader's operator limit; a counted test checks a form fan-out and the glyph blanking). A strip and a sanitise in one transaction list what they kept once. Text under a blend mode other than `Normal` or a soft mask has no colour for the low-contrast flag, in `reveal` too (`laminapdf-text`'s `Glyph::color`), and the strip lists it (`blended-text`). Invisible and clipped runs are listed as kept only when they stay. `Tee` moved to `laminapdf-content` (public), and `ContentOps::show_places` ties a glyph outside every object or inside a form to its operator.
- **Review round 2.** A clip or an unpainted end (`W`, `W*`, `n`) inside an off layer stays, so the clip still clips and the path doesn't join the next one. A path built inside an off layer and painted outside it stays (an unfinished path object is never removed; its paint decides), and a removed path object that continues one an earlier object began is ended with `n`. A sequence that keeps part of what it holds loses its inline replacement text (`Removal::cleared`), and the replacement text of every structure element above an element that lost content goes too, up to 64 levels; a named property list, or a form's structure element, that could carry removed text is listed (`alternate-text-kept`; clearing a form's elements is [#928](https://github.com/laudebugs/laminapdf/issues/928)). A page over the reader's operator limit charges the work done before it gave up when the interpreter stops it; one whose content can't even be parsed is only listed (fixed in round 3). Stroked text reaches by half its line width, and text in a Type 3 font never counts as off the page. Each operator is charged once (the interpreter's count), and the check skips pages the strip found nothing on when no form changed; the work limit is 64 million steps, a step per operator a page or form runs and per glyph each time a page is read (the guide gives the figures). Text under an annotation is counted by runs. An annotation whose normal appearance is in an off layer but whose rollover or down appearance would show stays and is listed as undecided.
- **Review round 3.** A removed path object is always written as `n`: its paint ended whatever was pending (a clip, a subpath an earlier object began), and the `n` ends it the same way, so a clip still clips and an earlier subpath isn't painted later. What each pass keeps is carried to the next, so replacement text an earlier pass couldn't clear stays listed once a later pass no longer sees what went; an emptied sequence whose end lies in a text object that stays is listed too (`alternate-text-kept`). A page whose content can't be parsed past the operator limit charges the limit's work, and a content stream several pages share is parsed once. A font given as a direct dictionary counts as Type 3 for the page's edge (kept), and an object near the edge is counted once. Clearing a named property list in the page's own copy of its resources is left for later ([#929](https://github.com/laudebugs/laminapdf/issues/929)): such text is listed.
- **Final review round.** A form whose content is past the operator limit charges the limit's work, as a page's does. The page list is read once per batch of 64 pages and pass, and once by the check, not once a page. Only replacement text the strip couldn't clear is carried across passes; every other kept item comes from a page's last pass. A font given as a direct dictionary is read through the names the text object sets it by: Type 3 stays kept, any other font is judged by its glyphs as an indirect one is. With a clip pending, a removed path keeps its construction, ended by `n`, so the clip is exactly what it was.
- **Width of a removed glyph's gap**: the exact advance, for covered text too. The owner has since chosen a fixed placeholder advance for redaction ([#966](https://github.com/laudebugs/laminapdf/issues/966)), and [E12q](../ongoing/E12q-strip-covered-placeholder.md) will give covered glyphs the same one ([#926](https://github.com/laudebugs/laminapdf/issues/926)).
- **Hidden text inside Form XObjects** (low contrast, tiny, covered) is kept and reported, not removed, which narrows [#908](https://github.com/laudebugs/laminapdf/issues/908): the owner decided on 2026-12-03 ([#927](https://github.com/laudebugs/laminapdf/issues/927)) to edit a shared form only when every place that draws it hides the text, and otherwise to keep and report the text. That rule is not built yet.
- **Not covered:** annotations whose rectangle lies wholly off the page ([#923](https://github.com/laudebugs/laminapdf/issues/923)), optional content inside tiling patterns and Type 3 glyph procedures ([#924](https://github.com/laudebugs/laminapdf/issues/924)), and a form whose text clips in a mode set outside the text object, since no recorder runs on forms ([#925](https://github.com/laudebugs/laminapdf/issues/925)). The fuzz, pdf.js and veraPDF tests of plan §9 stay in [#912](https://github.com/laudebugs/laminapdf/issues/912).

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
