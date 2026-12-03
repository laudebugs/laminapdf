# E11l — Wipe the passwords held with documents and merge inputs

| Field | Value |
| --- | --- |
| ID | `E11l` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11c](./E11c-remove-security.md) |
| ADRs | Follows [0017](../../decisions/0017-versioning-and-release.md) (a breaking change takes a minor version) |
| Branch | `fix/e11l-wipe-held-passwords` |
| PR title | `fix(ops)!: wipe the passwords held with documents and merge inputs` |
| Size | S (< 200) |
| PR | [#990](https://github.com/laudebugs/laminapdf/pull/990) |

## Goal

Wipe every password the Rust side holds for as long as a document or a merge input lives, and tell readers which copies JavaScript can't wipe ([#902](https://github.com/laudebugs/laminapdf/issues/902)).

## Context

- [E11c](./E11c-remove-security.md) (#898) made `laminapdf_cos::Document`'s own copy of the open password, the file keys and `Secret` wipe themselves on drop.
- `OpenOptions` still held the password as a plain `Vec<u8>`, and `MergeInput::password` was a public `Option<String>`.
- [Stability policy](../../stability-policy.md): while the version is `0.x`, a breaking change takes a `minor` changeset.

## Scope

**In scope**

- `OpenOptions`'s password, its clones and the options `Document::reopen_options` hands out
- `MergeInput::password` as a `Secret` (a breaking change)
- The WASM bindings' passwords for opening, adding a source and merging, and the desktop engine's merge files
- A reader-facing account of what JavaScript can't wipe

**Out of scope** (and which todo covers it)

- `RenderOpenOptions` and the CLI's `Settings` (no todo)
- `hayro-syntax` 0.8.0, which keeps a render document's password until the document closes: third-party code (no todo; a question for the owner)
- Buffers that carry a password across a boundary, such as the JSON of a `setEncryption` op or the desktop's IPC strings (no todo)

## Tasks

- [x] `OpenOptions` holds the password in a wiped buffer
- [x] `MergeInput::password` is an `Option<Secret>`
- [x] The WASM bindings hand their password buffers on without copying, and the desktop engine's merge files hold a wiped `Password`
- [x] The guide, the TSDoc and the rustdoc say what is wiped and what isn't
- [x] A `minor` changeset

## Acceptance criteria

- [x] No `laminapdf-cos` or `laminapdf-ops` document, and no merge input, holds a password in an unwiped buffer
- [x] `Debug` of a `MergeInput` doesn't print its password
- [x] Opening, reopening and merging with passwords behave as before
- [x] The WASM size budgets hold

## Post-merge checks

None.

## Tests

Unit tests in `laminapdf-cos` and `laminapdf-ops`, the merge and encryption tests of `laminapdf` and `laminapdf-save`, and the SDK's tests over the rebuilt modules.

## Docs to update

The password guide, the E11 plan, the full-editor plan, `docs/agents/api-reading-and-editing.md`.

## Risks and open questions

Wiping can't be observed from safe Rust, so the types are the guarantee. Whether to patch `hayro-syntax`, ask upstream or accept its copy is the owner's call.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh clone, added this file in `ongoing/` in its first commit
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
