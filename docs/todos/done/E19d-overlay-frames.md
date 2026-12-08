# E19d — Edit mode's overlay: one update a frame, only what changed

| Field | Value |
| --- | --- |
| ID | `E19d` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19a](../done/E19a-edit-mode-measurements.md) |
| ADRs | None |
| Branch | `perf/e19d-overlay-frames` |
| PR title | `perf(content): draw Edit mode's overlay once a frame and keep its nodes` |
| Size | M (200–400) |
| PR | [#1040](https://github.com/laudebugs/laminapdf/pull/1040) |

## Goal

Every pointer move in Edit mode empties and rebuilds the SVG of every mounted page, and reads layout straight after writing it, which makes the browser lay the page out again inside the event. On a webview that delivers pointer moves faster than frames, a drag does this several times a frame. This PR draws the overlay at most once a frame, changes only the nodes whose view changed, and reads layout once per gesture.

## Context

- `packages/content/src/layer.ts` `show` and `#draw`: `replaceChildren` on each slot's SVG and labels for every render, the Edit text outlines included
- `packages/content/src/controller.ts` `#render`, `#move`, `#hover`, `#pagePoint`; `packages/comment/src/page-points.ts` `pointOn`: `getBoundingClientRect`, `clientWidth` and the scroll offsets read on every move
- `packages/viewer/src/view/viewer.ts` `#remountLayers`: an edit unmounts and mounts the layer's slot, the box being typed into with it
- [E19a](../done/E19a-edit-mode-measurements.md): the drag and hover frame times

## Scope

**In scope**

- `ContentLayer.show` keeps the view and draws in the next animation frame; a call that must be on screen now (focus, measuring the typed box) flushes
- Each slot keeps its nodes: the frame, the stem, the guides, the hover, the draft and the outlines path update their attributes, and a part whose view object is the same as last frame is skipped
- Only the slots of pages a view names, or named last frame, are drawn
- The page's rectangle and scale are read at pointer down and on scroll, zoom and resize, not on every move
- The layer keeps its slot across an edit's remount when the page's size is the same

**Out of scope** (and which todo covers it)

- React's renders: E19e
- Moving the overlay to a canvas: not needed unless E19a's figures say so after this PR

**Editor facts**

- **Crates and packages:** `@laminapdf/content`, `@laminapdf/comment` (`pointOn`), `@laminapdf/viewer` (the remount)
- **`SaveConstraint`:** none
- **Web vs desktop:** the same code; WebKit's webview gains most
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [x] Load `/write-readable-code` before writing
- [x] `layer.ts`: split `#draw` into one updater per part, each holding its node and the view it last drew
- [x] `layer.ts`: the frame scheduler and `flush()`; `typed()`, `typedHeight()`, `focusEditor()` and `focusRunEditor()` flush first
- [x] `controller.ts`: a gesture's page rectangle cached from pointer down; `#hover` skips a move within the same frame
- [x] `viewer.ts`: a layer may say it keeps its slot across `invalidate` (an optional `onInvalidate` in place of unmount and mount)
- [x] `packages/viewer/perf/`: the drag scenario counts layouts per frame
- [x] The gallery and the e2e suites that read the overlay wait a frame where they assumed a synchronous draw: none needed; the suites poll what they read (`soon`) and pass unchanged

## Acceptance criteria

- [x] A drag of 200 pointer moves inside one frame writes the DOM once (a browser test that counts mutations)
- [x] A drag touches no node of a page it isn't on (the same test)
- [x] No forced layout inside a pointer-move handler during a drag (a layout count per frame, which this PR adds to E19a's drag scenario, is one): the harness counts the layout reads inside `pointermove` handlers; 0.01 a frame dragging an added rectangle (the gesture's first read) and 0 dragging the file's own and hovering, in all three browsers, against 0.6–2.1 on main
- [x] The box being typed into keeps its focus, caret and text across an edit on its page
- [x] E19a's drag frame times, before and after, in the PR description for all three browsers (report-only, ADR 0018 tier 11; the mutation and layout counts above are the lasting guard): unchanged on an Apple M1 Pro (Chromium 16.7 ms, Firefox 8.3 ms, WebKit 17 ms medians); the layout reads above are the change
- [ ] Checked by hand in the built web reader and the desktop app: drag, resize, turn, marquee, Edit points, the snap guides and typing look as before (the web reader, Chromium: a rectangle drawn, dragged, resized, turned and a marquee draw as on main, mid-gesture and after; the desktop app and Edit points not yet checked by hand)

## Post-merge checks

None.

## Tests

- `packages/content/test/` browser tests: the mutation counts, the kept slot, the flush before a measure
- The existing Edit mode e2e suites (web and desktop) unchanged in what they assert

## Docs to update

- `docs/agents/api-bindings.md`: `onInvalidate` on a page layer
- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): tick the to-do, record the figures

## Risks and open questions

- **A frame's delay between state and pixels** can break a test, or code, that reads the overlay straight after a change. `flush()` is the only way to draw at once; the browser tests find the callers that need it.
- **A cached rectangle goes stale** if the page scrolls under a held drag (auto-scroll, a wheel). The scroll listener refreshes it.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
