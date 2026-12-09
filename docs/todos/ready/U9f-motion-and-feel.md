# U9f — Transitions and feel, after drumrolls' motion standard

| Field | Value |
| --- | --- |
| ID | `U9f` |
| Status | `ready` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | None |
| ADRs | Follows [0024](../../decisions/0024-app-shell-ux.md) (the app shell) |
| Branch | `feat/u9f-motion-and-feel` |
| PR title | `feat(ui): transitions between screens and modes, press feedback and loading skeletons` |
| Size | L (400–800: split if the audit finds more) |
| PR | — |

## Goal

Round U7 gave Lamina its state model, hover and overlay motion, and reduced motion. Moving between screens and modes still cuts: opening a document, switching Read to Edit, opening a panel. The owner wants the app to feel smoother, with drumrolls as the reference. drumrolls' motion standard adds what U7 didn't: view transitions between screens with a direction, press feedback built into the shared controls, loading skeletons shaped like what they replace, and a written standard that every change follows. This todo brings those to Lamina.

## Context

- drumrolls `docs/standards/animation_standards.md`: the reference. Its rules to carry over: animate only to explain navigation, show a state change or acknowledge input; routine motion under 300 ms; explicit transition lists, never `transition: all`; transform and opacity, not size; one easing token per kind of motion; motion never gates focus, submission or dismissal; reduced motion and a missing View Transitions API fall back to plain updates
- drumrolls `app/src/lib/view-transition-compat.ts` and `app/src/lib/router.ts`: same-document View Transitions with typed directions and a fallback
- drumrolls `app/src/components/ui/Skeleton.tsx` and `LoadingState.tsx`: skeletons, and one live status outside the busy region
- [Motion and interaction states](../../plans/motion-and-states.md) and U7a–U7i: what Lamina has
- `packages/ui/src/motion.ts`, the motion tokens and `packages/ui/test/motion-rules.test.ts`

## Scope

**In scope**

- A motion standard for Lamina (`docs/guidelines/motion.md`), drawn from drumrolls' and Lamina's U7 rules, that later changes follow
- View transitions: home to document and back, switching modes (the mode's row and the inspector cross-fade; the page stays still), opening and closing the left rail and inspector, with a direction where one is meaningful; a fallback where the API is missing; nothing under reduced motion
- Press feedback in the shared Button, IconButton, tool toggles and swatches (a short scale on press, with the property listed in the transition)
- Skeletons for the panels that load: thumbnails, outline, history, comments, and the Recent list while it reads storage; one status announcement per panel
- An audit of the app's motion against the standard, with the fixes in this PR or follow-up todos

**Out of scope** (and which todo covers it)

- Haptics and sound (drumrolls' §7): a later todo if the owner wants them on the phone
- The page viewer's scroll and zoom, which have their own performance budget

## Tasks

- [ ] Write `docs/guidelines/motion.md`
- [ ] The view transition helper, with its fallback and reduced-motion check, and the transitions listed above
- [ ] Press feedback in the shared controls, with the motion rules test extended
- [ ] The Skeleton component and the panel skeletons
- [ ] The audit and its fixes
- [ ] A design canvas or short recording for the owner to judge the feel before merging

## Acceptance criteria

- [ ] Every transition finishes within 300 ms and none animates size or layout
- [ ] With reduced motion on, every view transition is skipped and every skeleton is still
- [ ] Focus lands on the destination's heading after a transition, as without one
- [ ] The motion rules test checks the new transitions' property lists
- [ ] The owner has approved the feel

## Post-merge checks

None.

## Tests

Browser tests for each transition's fallback and reduced-motion path, focus after a transition, and the skeletons' single status; the existing motion rules test extended.

## Docs to update

`docs/guidelines/motion.md` (new); the motion and states plan; design language §8 (motion); the plan's U9 to-do.

## Risks and open questions

- View transitions snapshot the page; on a large document the snapshot must leave the page canvas out, or switching modes stutters. Measure with the viewer perf harness
- Taste: the owner judges the feel; build a prototype before polishing

## Definition of done

- [ ] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [ ] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
