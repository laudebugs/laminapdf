# E11i — Sanitiser follow-ups: hidden content, outside references and tests

| Field | Value |
| --- | --- |
| ID | `E11i` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11d](./E11d-sanitiser.md), [E11h](./E11h-strip-hidden-content.md) |
| ADRs | Follows [0021](../../decisions/0021-pdf-javascript-policy.md), [0022](../../decisions/0022-content-stream-editing.md) |
| Branch | `fix/e11i-sanitiser-follow-ups` |
| PR title | `fix(ops): close the sanitiser follow-ups` |
| Size | L (400–800) |
| PR | [#963](https://github.com/laudebugs/laminapdf/pull/963) |

## Goal

Close the follow-ups [E11d](../done/E11d-sanitiser.md) and [E11h](../done/E11h-strip-hidden-content.md) left that need no decision: hidden content in places the strip didn't reach, references to outside files it didn't cover, and the tests the E11 plan's §9 lists.

## Context

- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.3 (the ops) and §9 (tests)
- ISO 32000-2 §8.7.3 (tiling patterns), §9.6.4 (Type 3 fonts), §9.3.6 (clipping render modes), §14.6.2 (named property lists), §14.7.5.4 (the parent tree), §14.11.5 (output intents), §14.11.7 (OPI)

## Scope

**In scope**

- Optional content in tiling patterns and Type 3 glyph procedures ([#924](https://github.com/laudebugs/laminapdf/issues/924))
- Text clipping a form sets outside its text objects ([#925](https://github.com/laudebugs/laminapdf/issues/925))
- Replacement text of a form's structure elements ([#928](https://github.com/laudebugs/laminapdf/issues/928)) and of named property lists ([#929](https://github.com/laudebugs/laminapdf/issues/929))
- `DestOutputProfileRef`, OPI dictionaries, the CLI's list of active-content holders and the file-name rule's look-alikes ([#917](https://github.com/laudebugs/laminapdf/issues/917))
- Fuzz, pdf.js, veraPDF and round-trip tests of the sanitiser ([#912](https://github.com/laudebugs/laminapdf/issues/912))

**Out of scope** (and which todo covers it)

- Annotations off the page ([#923](https://github.com/laudebugs/laminapdf/issues/923)), the width of a removed glyph's gap ([#926](https://github.com/laudebugs/laminapdf/issues/926)) and hidden text inside forms ([#927](https://github.com/laudebugs/laminapdf/issues/927)): each needs the owner's decision

## Tasks

- [x] Hidden content: patterns and glyph procedures, clipping in forms, form structure elements, named property lists
- [x] Outside references: `DestOutputProfileRef`, OPI, the CLI field, the file-name rule
- [x] Tests: a fuzz target, a pdf.js comparison, a veraPDF golden, the sanitiser fixtures in the round-trip suite
- [x] Docs and a changeset

## Acceptance criteria

- [x] Each issue in scope has a test that fails without its change

## Post-merge checks

- [ ] The nightly lane's `sanitise` fuzz leg runs

## Tests

- `crates/laminapdf-ops/tests/sanitise_hidden/places.rs` and `sanitise_review/outside.rs`, `crates/laminapdf-save/tests/`, `crates/laminapdf/tests/form_fill.rs`, `crates/laminapdf-cli/tests/reveal.rs`, `tools/roundtrip/`

## Docs to update

- The E11 plan, `docs/agents/`, the guide "Check what a file hides", `fuzz/README.md`, `fixtures/README.md`

## Risks and open questions

None.

## As built

The [E11 plan](../../plans/editor/e11-security-and-sanitisation.md) records it under "As built in E11i". Two limits remain. A mode a caller sets before drawing a form is not followed to the form it draws: after any such draw, every form's text that sets no mode of its own stays. A marked-content sequence on a page that draws a form keeps its own replacement text when only the form loses content.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh clone, added this file to `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
