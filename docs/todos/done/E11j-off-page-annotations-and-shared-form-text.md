# E11j — Sanitiser: annotations off the page and hidden text in shared forms

| Field | Value |
| --- | --- |
| ID | `E11j` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11i](./E11i-sanitiser-follow-ups.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md) |
| Branch | `feat/sanitise-offpage-annotations-and-shared-forms` |
| PR title | `feat(ops): sanitise off-page annotations and hidden text in shared forms` |
| Size | XL (> 800) |
| PR | [#979](https://github.com/laudebugs/laminapdf/pull/979) |

## Goal

Build the two sanitiser rules the owner decided on 2026-12-03: removing hidden content also removes annotations that lie wholly outside the page ([#923](https://github.com/laudebugs/laminapdf/issues/923)), and takes hidden text out of a shared form when every place that draws the form hides it ([#927](https://github.com/laudebugs/laminapdf/issues/927)).

## Context

- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.3 (the ops and what E11h and E11i built)
- ISO 32000-2 §14.11.2 (page boxes), §12.5.3 (annotation flags), §8.10 (Form XObjects)

## Scope

**In scope**

- Annotations wholly outside the CropBox go, as those on off layers do; widgets and unapplied redactions stay and are listed; popups follow their parent; `reveal` counts them
- Low-contrast, tiny and covered text goes from a Form XObject only when every place that draws it hides it; otherwise it stays and is listed. Visible text never changes

**Out of scope** (and which todo covers it)

- The placeholder advance for covered glyphs ([#926](https://github.com/laudebugs/laminapdf/issues/926)): [E12q](../ongoing/E12q-strip-covered-placeholder.md) (split out of E12c)

## Tasks

- [x] Off-page annotations: one predicate in `laminapdf-model` for the sanitiser and `reveal`
- [x] Shared forms: judge every drawing, and edit a form only when all of them hide the text
- [x] Docs and a changeset

## Acceptance criteria

- [x] Each rule has tests, including one for every way a form's drawings can differ that keeps its text
- [x] `reveal --fail-on hidden-content` finds no off-page annotation after a sanitise, but for widgets and unapplied redactions

## Post-merge checks

None.

## Tests

- `crates/laminapdf-ops/tests/sanitise_hidden/off_page.rs` and `shared_forms.rs`

## Docs to update

- The E11 plan, `docs/agents/`, the guide "Check what a file hides"

## Risks and open questions

None.

## As built

The [E11 plan](../../plans/editor/e11-security-and-sanitisation.md) records it under "As built in E11j". Limits: a drawing where a form's text is off the page, clipped or invisible keeps the text, though a reader doesn't see it there either; one page that can't be read, or one stream that draws by names nothing resolves, keeps every form's text; and a file with hidden text in forms is read more times, which counts against the sanitiser's work limit. An annotation that doesn't scale with the page is judged as drawn at 100 %. A run judged covered as a whole loses all its glyphs in a form, as it does on a page.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh clone, added this file to `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
