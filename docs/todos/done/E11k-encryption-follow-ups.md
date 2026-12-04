# E11k — Encryption follow-ups: protected pages as forms, and the viewer's summary

| Field | Value |
| --- | --- |
| ID | `E11k` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E5i](./E5i-interchange-flatten-summary-ui.md), [E11c](./E11c-remove-security.md), [E11f](./E11f-protect-dialog-and-inspector.md) |
| ADRs | Follows [0006](../../decisions/0006-op-log-and-undo.md) |
| Branch | `fix/encryption-follow-ups` |
| PR title | `fix(ops): place protected pages and summarise encrypted files` |
| Size | S (< 200) |
| PR | [#987](https://github.com/laudebugs/laminapdf/pull/987) |

## Goal

Close two gaps encryption left: a page of a protected PDF can't be placed as a form even with its password ([#903](https://github.com/laudebugs/laminapdf/issues/903)), and the web reader's comment summary fails on a file that needs a password ([#823](https://github.com/laudebugs/laminapdf/issues/823)).

## Context

- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.2: copying out of a protected file, decided in [#900](https://github.com/laudebugs/laminapdf/issues/900)
- [E5 plan §5](../../plans/editor/e5-review-stamps-interchange.md#5-saving-and-the-save-constraint): the summary and every export work on any document once opened

## Scope

**In scope**

- A page placed as a form is read from the source document held under the blob's ID, as it was opened and authorised
- The viewer's comment summary is laid out by the open document, in its text copy
- The viewer's form data import opens its scratch copy with the worker's passwords, since it failed the same way

**Out of scope** (and which todo covers it)

- Trying an empty R2–R4 owner password without being given it: the owner's call ([#988](https://github.com/laudebugs/laminapdf/issues/988))
- Wiping `OpenOptions`'s and `MergeInput`'s passwords ([#902](https://github.com/laudebugs/laminapdf/issues/902))
- The desktop's permissions password prompt ([#946](https://github.com/laudebugs/laminapdf/issues/946)) and its comments work ([E5j](../ready/E5j-desktop-review.md))

## Tasks

- [x] Form placement reads a held source
- [x] The viewer's summary and form data import
- [x] Tests, docs and a changeset

## Acceptance criteria

- [x] A page of a file that needs a password, or forbids copying, is refused until its source has the permissions password, then placed
- [x] In Chromium, Firefox and WebKit the worker summarises, exports comments from and imports form data into a file that needs a password

## Post-merge checks

None.

## Tests

- `crates/laminapdf-save/tests/copy_out_of_protection.rs`, `packages/sdk/test/content-objects.test.ts`
- `apps/web/e2e/interchange.e2e.test.ts`: the summary of a file that needs a password
- `packages/viewer/test/browser/encrypted-interchange.browser.test.ts`, with a save that rewrites the file before the summary

## Docs to update

- The E11 plan, `docs/agents/`, the recipe "Place images and shapes on a page", the `owner-password-required` and `content-object-invalid` pages

## Risks and open questions

- An R2–R4 file whose owner password is empty opens with the user's limits, and a placement is refused until the caller gives the empty password for the source, as for every other copy. Whether to try it unasked is the owner's call ([#988](https://github.com/laudebugs/laminapdf/issues/988)).

## Definition of done

- [x] Claimed: the work PR, opened from a fresh clone, added this file to `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
