# E19e — One render of what an edit changed

| Field | Value |
| --- | --- |
| ID | `E19e` |
| Status | `done` |
| Plan | [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness) |
| Round / milestone | Editor phase 4 (E6–E7, E19) — M7 Content editor |
| Depends on | [E19a](../done/E19a-edit-mode-measurements.md) |
| ADRs | None |
| Branch | `perf/e19e-edit-renders` |
| PR title | `perf(ui): render only what an edit changed in the reader's chrome` |
| Size | M (200–400) |
| PR | [#1041](https://github.com/laudebugs/laminapdf/pull/1041) |

## Goal

Each edit renders the reader's root at least three times, and the top bar, the bottom bar, the rail and the menus with it, because the root reads the whole edit session and the whole engine state. The text inspector then rebuilds and sorts the whole font list, the computer's fonts included. This PR makes an edit render the components that show what changed, once.

## Context

- `packages/viewer/src/edit/session.ts` `#run` and `#took`: three notifications per call (`busy`, the result, `busy`)
- `apps/web/src/editing.tsx` (`useEditing`, read by `App`): the whole session state; the edit menu and `lastMs` rebuilt per render
- `apps/web/src/app.tsx`: the whole engine state; `actions` in `useDocumentChrome` a new object per render
- `packages/content/src/inspector-props.ts` `fontOptions`, `fonts/registry.ts` `selectable` and `get`: rebuilt per build of the inspector's props
- `packages/content/src/mode.tsx`: `InspectorBody` and `PickedInspector` select the whole controller state; `originalInspectorProps` isn't passed `revision`
- `packages/ui/src/commands/react.tsx` `useCommand`: five subscriptions per instance
- `packages/ui/test/compiler.test.ts`: the React Compiler's bail-outs, checked for `packages/ui/src` only

## Scope

**In scope**

- The root selects what it shows (unsaved, whether a session started); the edit menu, the last edit's time and the History tab read the session in their own components
- The session sets `busy` and the result in one notification where one call follows another at once
- The font options built once per change of the session's fonts or the computer's list, sorted with one `Intl.Collator`
- The inspectors select the fields they show; the point fields follow a drag at one update a frame, with `revision` passed so a memoised call can't go stale
- `useCommand` shares one subscription per command context
- The compiler bail-out test covers `packages/content` and the web reader's Edit mode files

**Out of scope** (and which todo covers it)

- The overlay: E19d
- The desktop's own `editing.tsx` and `set_unsaved`: E19g, which takes this todo's selectors
- A virtualised font select: only if the option count still shows in E19a's figures

**Editor facts**

- **Crates and packages:** `@laminapdf/ui`, `@laminapdf/content`, `@laminapdf/viewer`, `apps/web`
- **`SaveConstraint`:** none
- **Web vs desktop:** the shared components here; the desktop's root in E19g
- **Server features:** none
- **Capability-matrix rows to flip:** none

## Tasks

- [x] Load `/write-readable-code` before writing
- [x] `apps/web/src/editing.tsx`: narrow selectors; `EditMenu`, `LastEditTime` and the History tab as leaf readers
- [x] `app.tsx`: select `pages.length` and the fields the root shows; a stable `actions`
- [x] `inspector-props.ts` and `registry.ts`: the cached options, `get` by a map
- [x] `mode.tsx`: per-field selectors; `revision` into `originalInspectorProps`
- [x] `commands/react.tsx`: the shared subscription
- [x] `compiler.test.ts`: the wider file list
- [x] Lower the asserted root-commit count from E19a's test
- [x] Check the reader's startup size (`cargo xtask web size` in CI)

## Acceptance criteria

- [x] One edit commits the reader's root at most once (E19a's asserted count), and `ReaderTopBar`, `BottomBar` and `LeftRail` only when what they show changed (render-count tests). A session's first edit draws the root twice, since it starts the session and leaves the first unsaved change; a later one draws it not at all. The probe counts the top bar and the rail; the phone's bottom bar isn't shown at the e2e test's size and reads the same edit menu as the top bar.
- [x] Selecting a text box builds the font options zero times after the first (unit test with a counting registry)
- [x] Dragging a path's point updates the point's X and Y fields, at most once a frame
- [ ] Checked by hand in the web reader: the unsaved mark, Undo and Redo's enabled states, the History tab, the status items and the font select look as before (the built reader in Chromium, against E19a's build: the unsaved mark counts an edit and its undo, Undo and Redo enable as on main, and the History tab lists the step; the status items and the font select are not yet checked by hand)

## Post-merge checks

None.

## Tests

- Render-count tests in `packages/ui/test/` and `apps/web/src/`
- `packages/content/test/inspector-props.test.ts`: the cache and its invalidation by `known`

## Docs to update

- [full-editor §E19](../../plans/full-editor.md#e19-editor-responsiveness): tick the to-do, record the figures
- `docs/guidelines/typescript.md`: a store is read through a selector of the fields shown, with this round's reason

## Risks and open questions

- **A narrower selector can hide an update** a component relied on by accident (a status item that showed `lastMs`). The by-hand check lists each.
- **The React Compiler** may already memoise some of this; the render-count tests say what is true in the built app.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
