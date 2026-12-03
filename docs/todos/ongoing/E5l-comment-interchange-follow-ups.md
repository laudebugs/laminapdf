# E5l — Comment follow-ups: hidden comments, shown comments, section titles and file drops

| Field | Value |
| --- | --- |
| ID | `E5l` |
| Status | `ongoing` |
| Plan | [E5 plan §2.3](../../plans/editor/e5-review-stamps-interchange.md#23-interchange-and-the-summary) ([full-editor §E5](../../plans/full-editor.md#e5-review-stamps-and-interchange)) |
| Round / milestone | Editor phase 3 (E4–E5) — M6 Annotator |
| Depends on | [E5i](../done/E5i-interchange-flatten-summary-ui.md) |
| ADRs | Follows [0006](../../decisions/0006-op-log-and-undo.md), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) |
| Branch | `feat/e5l-comment-follow-ups` |
| PR title | `feat(ui): close the comment export, flatten and import follow-ups` |
| Size | M (200–400): three small library additions and their use in the web reader |
| PR | [#959](https://github.com/laudebugs/laminapdf/pull/959) |

## Goal

Close the four gaps E5i left between the web reader and Paper C06 and C07 ([#825](https://github.com/laudebugs/laminapdf/issues/825), [#827](https://github.com/laudebugs/laminapdf/issues/827), [#828](https://github.com/laudebugs/laminapdf/issues/828), [#829](https://github.com/laudebugs/laminapdf/issues/829)).

## Context

- **Design (Paper):** [C06](../../design/paper/comment-review.md#c06-import-and-export-comments), [C07](../../design/paper/comment-review.md#c07-flatten-and-comment-summary)

## Scope

**In scope**

- Comment threads say which comments don't show on screen, and Flatten counts them apart
- An export takes comment IDs, so "Shown in the panel" writes exactly those comments
- Markdown's page headings carry the outline's section titles
- Dropping an `.xfdf` or `.fdf` file on the web reader opens Import

**Out of scope** (and which todo covers it)

- Dropping a file on the desktop's window: [E5j](../ready/E5j-desktop-review.md)

## Tasks

- [ ] `PageComment::hidden` and the Flatten dialog's "Not counted" line
- [ ] `ExportCommentsOptions::ids` and its use in the Export dialog
- [ ] Section titles in Markdown's page headings
- [ ] The file drop

## Acceptance criteria

- [ ] A test fails without each change
- [ ] The drop and the dialogs were tried in the built reader in a browser

## Post-merge checks

None.

## Tests

- `crates/laminapdf/tests/comments.rs` and `interchange.rs`, `crates/laminapdf-interchange/tests/formats.rs`
- `apps/web/src/comment/` unit tests and `apps/web/e2e/interchange.e2e.test.ts`

## Docs to update

- [C06 and C07 as built](../../design/paper/comment-review.md#c06-import-and-export-comments)
- `docs/agents/api-*.md` and the docs site's annotating help

## Risks and open questions

- None

## Definition of done

- [ ] Claimed: the work PR added this file in `ongoing/` in its first commit
- [ ] The change follows the guidelines that apply to it
- [ ] `/code-review` process followed, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR, board regenerated
