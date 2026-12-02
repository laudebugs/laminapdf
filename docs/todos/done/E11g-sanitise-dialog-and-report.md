# E11g — Sanitise dialog and report

| Field | Value |
| --- | --- |
| ID | `E11g` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11d](./E11d-sanitiser.md), [E11h](./E11h-strip-hidden-content.md) |
| ADRs | Follows [0010](../../decisions/0010-platform-adapter.md) |
| Branch | `feat/e11g-sanitise-dialog` |
| PR title | `feat(ui): the Sanitise dialog and its removal report` |
| Size | L (400–800) |
| PR | [#935](https://github.com/laudebugs/laminapdf/pull/935) |

## Goal

The screens for E11d's sanitiser: the dialog that shows what a file hides and lets a person choose what to remove, and the report panel that lists what went. Opens the web and desktop columns of G.08, G.09 and G.10, and G.13's web column; G.13's desktop cell is not done (see As built and #938).

## Context

- **Design (Paper):** [G07 Sanitise](../../design/paper/sign-protect-redact.md#g07-sanitise). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.3 (the ops and the report) and §5 (the signed-file rows)
- [E11d](../done/E11d-sanitiser.md): `Sanitise`, the strip ops and `SanitiseReport` this PR draws, including its warnings (`field-formatting-removed`, `xfa-only-content-removed`, `conformance-claim-removed`, and `redaction-marks-kept`: unapplied redactions stay, [#907](https://github.com/laudebugs/laminapdf/issues/907)), and the file's `/ID[0]`, which the rewrite keeps and which links the sanitised file to its source (a candidate for a dialog note)
- [E11h](../done/E11h-strip-hidden-content.md): the hidden-content category, split from E11d, so the dialog has every row and opens G.13's columns too. The report now lists what went in `hiddenContent` and what hidden content stayed, item by item, in `hiddenKept` (`KeptItem { kind: KeptKind, object, index, count }`: invisible OCR text, clipped text, unapplied redactions, text under annotations, undecided layers and the rest), which the Kept section draws. Hidden content needs content editing: the web reader opens documents in the base module, so the dialog and the #911 preview must run in the extract or text module (naming `hidden-content` in the base module throws `extract-module-not-loaded`; `hidden-content-kept` is only the base module's warning)
- Which objects hold active content outside actions (`Disclosure::active_holders`) is in the library but not in `laminapdf reveal`'s output ([#917](https://github.com/laudebugs/laminapdf/issues/917)): the dialog can list them from the library; the CLI field is a follow-up
- The "found" counts need a preview API, new work tracked in [#911](https://github.com/laudebugs/laminapdf/issues/911): an SDK `reveal()` or `sanitise(…, { dryRun })`. Applying and undoing a sanitise is no preview: on a clean file it leaves no undo step and asks for a rewrite (`rewriteRequested`, `cancelRewrite`)

## Scope

**In scope**

- Building the preview API ([#911](https://github.com/laudebugs/laminapdf/issues/911)): an SDK `reveal()` binding or `sanitise(categories, { dryRun: true })` returning the report without changing the document, through `laminapdf`, `laminapdf-wasm` and `@laminapdf/sdk`, and the dialog's counts per category before removal drawn from it
- The dialog: summary of what was found, the Preset select (Custom, Before sharing outside the organisation, Everything), the category checklist with counts and expandable item lists, "Earlier versions" always on, the dynamic-XFA warning, the signed-file notice, the scanning and nothing-found states
- The report panel: a section per category, a "Kept" section, the post-removal scan, **Export report…** (JSON or text) and **Copy as text**
- `security.sanitise` in the More menu and the palette, and the offer from Share and Export when the file has scripts or attachments
- Phone: the dialog and the report as large-detent sheets
- Help page: sanitising a PDF

**Out of scope** (and which todo covers it)

- None

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.08`, `G.09`, `G.10` (web and desktop); `G.13` on the web only (the desktop can't remove hidden content yet, #938)
- **Crates and packages:** `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk` (the preview API), `@laminapdf/ui`, `apps/web`, `apps/desktop`
- **`Op` variants:** none new
- **`SaveConstraint`:** as E11d's
- **Web vs desktop:** identical, except that the desktop can't remove hidden content yet (its engine is built without `content-edit`; see As built and #938)
- **Server features:** none
- **Capability-matrix rows to flip:** `G.08`, `G.09`, `G.10` → `round-trip` (web, desktop); `G.13` → `write` (web only; the desktop cell stays open, see As built)

## Tasks

- [x] The preview API (#911) in the core, WASM and SDK, with tests
- [x] The dialog with its presets, counts and states
- [x] The report panel and its exports
- [x] The command, menu entries, Share and Export offer and phone sheets
- [x] Playwright and WebdriverIO scenarios; axe on each screen
- [x] Help page

## Acceptance criteria

- [x] The preview reports, for a file, the same items a sanitise of it then removes, and changes nothing (no undo step, no rewrite request)
- [x] Choosing a preset ticks the categories G07 shows, and the button's count follows the selection
- [x] After removal the report matches the ops' results and the scan shows nothing left in the removed categories
- [x] The exported report holds object numbers and counts and no document text
- [x] The checklist, counts and expand buttons are keyboard- and screen-reader-ready (axe clean)

## Post-merge checks

None.

## Tests

- Vitest for the preset logic, counts and report panel
- Playwright and WebdriverIO: sanitise `hidden-everything.pdf`, read the report, save, reopen and run the scan

## Docs to update

- User help: sanitising a PDF
- [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) and its §10 to-dos
- `docs/capabilities/manifest.toml` statuses (regenerated via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## As built

- **The preview API ([#911](https://github.com/laudebugs/laminapdf/issues/911)).** `laminapdf_ops::Document::preview_sanitise(categories)` runs a `Sanitise` in a transaction it then rolls back, so its report is the one applying it gives and the document keeps no change, no undo step and no rewrite request; the façade's `preview_sanitise`, WASM `previewSanitise`, and the SDK's `doc.previewSanitise(categories?)` (a method of its own rather than a `dryRun` option, so `sanitise` keeps one return type; hidden content needs the extract or text module, as for `sanitise`). Tests: the façade's `sanitise.rs` checks the preview equals the sanitise's report on all nine sanitiser fixtures and leaves no change, undo step or rewrite request; the SDK's tests do the same in the base and the extract module; the desktop engine's process test does it over the pipe.
- **The web reader** opens documents in the base module, so the viewer client's `previewSanitise` moves the document to its extract-module copy (`editInTextCopy`) when `hidden-content` is asked for; the sanitise that follows runs there, and a restarted worker moves it again. `EditResult` carries `sanitised`. Export…'s offer previews only the attachments and active content, which the base module reads, so opening Export… doesn't load the extract module.
- **The desktop** asks its engine through the edit call (`EditCall::PreviewSanitise`, protocol version 17), and `EditReport` carries the report as JSON. The engine is built without `content-edit`, which removing hidden content needs: measured on 2026-12-02 (macOS Arm64, the release engine's size settings), it would take the stripped engine from 7,273,552 to 8,746,432 bytes and the gzipped one from 3,344,744 to 4,080,607, past the installer's 17 MB budget (the `.deb` measured 16,703,530 on 2026-11-30; desktop plan §4). So the desktop's Hidden layers row says it can't remove hidden content yet, and G.13's desktop cell stays open ([#938](https://github.com/laudebugs/laminapdf/issues/938)).
- **Shared UI** (`@laminapdf/ui`'s `security/`): the presets, counts, item words and the report as text and JSON (`sanitise.ts`), the store over a `SanitiseHost` (`sanitise-flow.ts`), the dialog, the report panel (docked, or a large-detent sheet on a phone) and the Export… offer. The command `security.sanitise` is in the web's More menu, the desktop's File menu and the palette; from Read mode it moves to Edit first. Undo takes the report away with the removal.
- **The scan after the removal** is the same preview again, counting what is left in the removed categories but Earlier versions, which go when the file is saved.
- **Review round 1.** A sanitise that removes nothing but earlier versions changes no object, so the model keeps no undo entry, only the rewrite request; both apps now record it as a step of its own (the viewer worker's and the desktop's `rewrites`), whose undo drops the request (`cancelRewrite`; the desktop's new `EditCall::CancelRewrite`) unless another such step still needs it, and whose redo applies the op again; a restarted worker or engine replays it the same way. The report and the toast's Undo name the step the sanitise made, never an earlier one, and on the desktop only while its tab shows. The dialog previews the base categories together (one at a time when that fails, each failing one shown as unavailable with words) and hidden content apart; the button and Earlier versions count from a preview of the categories ticked, read 150 ms after the ticks rest, one at a time. Errors are words, never the engine's message. Lists show 200 items and how many more. Item words and the JSON export name only known subtypes and events (anything else is `other`). `preview_sanitise` rolls back through a guard when the op panics.
- **Review round 2.** The dialog says "Nothing hidden to remove" only when it read every category and found nothing; a category it couldn't read (the desktop's hidden content, or a module that didn't load) keeps the checklist, its row saying why, and the status names what wasn't checked. Each toast's Undo keeps the step its sanitise made. The desktop's flow refuses its calls while another tab shows (`document-not-shown`, in words). A document whose edit couldn't be taken back refuses further edits with a code of its own, `edit-diverged` (a new package error code; the desktop's engine already used it), which the dialog maps to words. The rewrite-only steps moved into `RewriteSteps` (`@laminapdf/viewer/edit-history`), shared by the worker and the desktop: a rewrite-only step the depth limit drops keeps the rewrite for good, so a later one's undo no longer cancels it. A save with a rewrite pending rewrites the file and empties the history, so a rewrite-only step is never left after a save (tested on both). Lists put only the items shown in words, once, and counts are grouped ("and 99,800 more"). New public API is tagged `@since 0.9.0` / `Added in 0.9.0`: 0.8.0 shipped on 2026-12-01 without it.
- **After CI.** The Export… offer pushed the export dialog's buttons below a 720-pixel window, which no dialog could scroll: every dialog now fits the window, its content scrolling under actions that stay at its foot (`dialog.css`), tested at 1280 × 600 with the offer shown, with axe. The offer counts as scripts only what runs JavaScript (and XFA): a link to the web made it offer for any file with links. The engine test of the preview holds with `content-edit` unified in by a workspace build.
- **After CI, in Firefox and WebKit.** A toast (the update's Reload) sits in a layer above modals and covered the export dialog's actions, now at the window's foot: the toast region publishes the height it takes (`--ui-toast-clearance`), and a dialog's overlay and a sheet's footer keep their actions above it. The sanitise e2e forced clicks on the categories' visually hidden inputs, which Firefox and WebKit can't scroll into view once the dialog scrolls; it now clicks a category's words, as a person does, and the UI suite checks real clicks, the preset following and Space from the keyboard at a short window, in all three browsers.
- **Deviations from G07** are recorded in [the area document](../../design/paper/sign-protect-redact.md#g07-sanitise): items are named by kind, page and object number (the report holds no document text), the dialog opens on Before sharing outside the organisation, the signed-file notice counts signatures rather than naming them ([#937](https://github.com/laudebugs/laminapdf/issues/937)), the offer is in Export… on the web and not yet on the desktop (#937), and the file's `/ID[0]` note is the owner's call ([#936](https://github.com/laudebugs/laminapdf/issues/936)).
- **The reader's startup budget** rises to 295,100 bytes for the command's handler hook, the viewer client's call and the offer's state (294,591 measured here); the dialog, report, flow and words load lazily.
- **Not checked here:** the gallery's screenshots of the new Sanitise route (its update times out on this machine and no workflow runs it), and the WebdriverIO scenario, which the full lane's `desktop-e2e` jobs run.
- **Update (2026-12-02, [#938](https://github.com/laudebugs/laminapdf/issues/938)).** The owner raised the installer's budget to 18 MB, and the desktop engine now builds with `content-edit`: the desktop removes hidden content like the web, and G.13's desktop cell is `write` (desktop plan §4).

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
