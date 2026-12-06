# E6j — Edit mode's content tools on the desktop

| Field | Value |
| --- | --- |
| ID | `E6j` |
| Status | `done` |
| Plan | [E6 plan §6](../../plans/editor/e6-adding-content.md#6-differences-between-the-shells) |
| Round / milestone | Editor phase 4 (E6–E7) — M7 Content editor |
| Depends on | [E6e](./E6e-content-tools-ui.md) |
| ADRs | Follows [0008](../../decisions/0008-desktop-shell.md), [0010](../../decisions/0010-platform-adapter.md) |
| Branch | `feat/e6j-desktop-content-tools` |
| PR title | `feat(desktop): add text, images and shapes in Edit mode` |
| Size | M (200–400) |
| PR | [#1004](https://github.com/laudebugs/laminapdf/pull/1004), [#1008](https://github.com/laudebugs/laminapdf/pull/1008), [#1010](https://github.com/laudebugs/laminapdf/pull/1010) |

## Plan: three steps (2026-12-05)

Found when starting: the desktop's engine client answers none of the reads Edit mode makes (`addedObjects`, `contentObjects`, `pathDetails`, `textRuns`, `planEditText`), and its engine is built without Lamina PDF's `text` feature, which lays out an added text box in a font given by its bytes. Edit mode itself is about 9,900 lines in `apps/web/src/content/`, tied to the web's `session.ts`, `save-flow.ts`, fonts and page marks. [E4h](../ongoing/E4h-desktop-annotations.md) is taking Comment mode to the desktop in steps, and this todo does the same for Edit mode, in three steps that each merge on their own:

1. **The engine's reads.** The engine is built with `text`, and the protocol, the engine and the desktop's engine client gain the five reads, answered from the document the edits change. A protocol round-trip test, and an engine test that adds a picture, a shape and a text box and reads them back.
2. **Share the mode.** The controller, layer, inspector and text tools move into a shared package behind a host (the engine's calls, the fonts, the save flow, the page marks), with the web as the first host. No behaviour change.
3. **Mount it on the desktop.** Edit mode in the desktop app, pictures from the OS clipboard and dragged from Finder or Explorer (converted to PNG at the edge when the core can't read them), the capability rows, the WebdriverIO scenarios and the README. This step moves the todo to `done/`.

Split when step 3 started (2026-12-06), because mounting the mode and bringing in the OS's pictures each make a PR of their own:

- **3a. The mode.** Edit mode mounted in the desktop window over the engine client, with Page marks, whose `pageMarks()` crosses the protocol as `Query::PageMarks`; the shared mode asks its host for the file's PDF/A and PDF/UA claims, `wouldViolate` and the text copy instead of a viewer. A WebdriverIO scenario adds text, a rectangle and a watermark, saves, and reads them back.
- **3b. The OS's pictures.** Pictures from the OS clipboard and dragged from Finder or Explorer, HEIC and the other formats the core can't read converted to PNG at the edge, the capability rows, and the todo to `done/`.

## As built (step 3b, 2026-12-06)

The webview sees neither a file dropped from Finder or Explorer (Tauri takes the drop) nor a paste outside a text field (WebKitGTK sends none), so the main process reads the picture and keeps its bytes for the window until the webview takes them. A picture the clipboard holds as pixels is decoded by `arboard` in memory-safe Rust, the one file the main process decodes ([ADR 0008 §10](../../decisions/0008-desktop-shell.md#10-opening-files-from-the-os)). `readImage` converts any picture the browser decodes to PNG, so HEIC is placed on macOS only: WebKitGTK and WebView2 can't decode it, and the dialog asks for a JPEG or PNG there. WebdriverIO stands in for the OS with `e2e_drop` and `e2e_copy_picture`; `MANUAL-OPEN.md` lists the checks of a real drag and clipboard. WebKitGTK's WebDriver moves no range input, so the picture scenario sets the opacity slider as Playwright's `fill` does in the web's.

## Goal

The desktop reader gets the Edit mode that [E6e](../done/E6e-content-tools-ui.md) built for the web: the same tools, handles and inspector over the desktop engine, and the OS clipboard and Finder or Explorer drag for pictures. E6e left the desktop out because the desktop has its own engine client, so the viewer client's new `addedObjects` call has to cross the engine protocol first.

## Context

- [E6e](../done/E6e-content-tools-ui.md) and [A01](../../design/paper/add-edit-content.md#a01-edit-mode-add-text-box), [A02](../../design/paper/add-edit-content.md#a02-place-image-and-shapes): the mode, its controller and layer are in `apps/web/src/content/` and `@laminapdf/ui`
- `apps/desktop/src/engine/desktop-engine-client.ts`: the desktop's implementation of the viewer client, which has no `addedObjects` yet
- [E6 plan §6](../../plans/editor/e6-adding-content.md#6-differences-between-the-shells): images in from the OS clipboard and drag from the file manager

## Scope

**In scope**

- `addedObjects(index)` in the engine protocol and the desktop engine client, answered by the engine's document
- Mounting Edit mode in the desktop app, from the code the web reader shares
- Picture paste from the OS clipboard and drag from Finder or Explorer; pictures the OS can decode but the core can't (HEIC and others) converted to PNG at the edge
- The desktop columns of the capability rows E6e flips on the web
- WebdriverIO scenarios for each tool on the three OSes

**Out of scope** (and which todo covers it)

- Fonts on the computer in the picker ([E6h](../ongoing/E6h-desktop-system-fonts.md))

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `A.01`, `A.12`, `B.01`, `B.02`, `B.04`, `B.05`, `B.09`
- **Crates and packages:** `apps/desktop`, `laminapdf-desktop-protocol`, `laminapdf-desktop-engine`
- **`SaveConstraint`:** as E6b–E6c
- **Web vs desktop:** desktop only
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `A.01` → `round-trip` (desktop); `A.12` → `round-trip` (desktop); `B.01` → `write` (desktop); `B.02` → `write` (desktop); `B.04` → `round-trip` (desktop); `B.05` → `round-trip` (desktop); `B.09` → `round-trip` (desktop)

## Tasks

- [x] `addedObjects` in the protocol, the engine and the client
- [x] Edit mode in the desktop app
- [x] Clipboard and drag-in pictures, with conversion
- [x] WebdriverIO scenarios

## Acceptance criteria

- [x] e2e on macOS, Windows and Linux for every tool
- [x] A picture pasted from the OS clipboard and one dragged from the file manager are placed

## Post-merge checks

None.

## Tests

- WebdriverIO; a protocol round-trip test for `addedObjects`

## Docs to update

- `apps/desktop/README.md`
- `docs/capabilities/README.md` through `cargo xtask capabilities`

## Risks and open questions

- The engine reads the objects from the same document the edits change; the web worker reads them from the edit model, and the desktop engine must too, not from a reopened copy

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
