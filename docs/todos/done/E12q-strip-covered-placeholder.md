# E12q — Covered text leaves the redaction placeholder when stripped

| Field | Value |
| --- | --- |
| ID | `E12q` |
| Status | `done` |
| Plan | [full-editor §E12](../../plans/full-editor.md#e12-redaction) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E12c](./E12c-apply-content-removal.md) |
| ADRs | Follows [0022](../../decisions/0022-content-stream-editing.md) |
| Branch | `feat/e12q-strip-covered-placeholder` |
| PR title | `feat(sanitise): covered text leaves a fixed gap` |
| Size | L (400–800): grown from M when the owner decided the cover goes too |
| PR | [#1161](https://github.com/laudebugs/laminapdf/pull/1161) |

## Goal

`StripHiddenContent` removes covered text (a failed redaction's black box) with the fixed 2 em placeholder and the line laid out again, as `ApplyRedactions` does (E12 plan §3.2, [#926](https://github.com/laudebugs/laminapdf/issues/926)); off-layer, low-contrast and tiny text keep the exact advance. Split out of E12c: the sanitiser ships, so the line layout and the text rewrite it needs (`laminapdf-content`'s `PlacedText`, `laminapdf-ops`' `redaction::apply::layout`) must come out from behind `cfg(laminapdf_unstable_redaction)` for it, which is this todo's call to make, not a side effect of E12c.

## Context

- [E12 feature plan §3.2](../../plans/editor/e12-redaction.md#32-where-the-text-after-a-removed-stretch-goes) (the hidden-content strip paragraph)
- E12c's engine: `crates/laminapdf-ops/src/redaction/apply/`, `crates/laminapdf-content/src/edit/redact.rs`

## Scope

**In scope**

- Ungate the placement primitive and the layout, keeping `ApplyRedactions` gated
- Covered glyphs through the layout in `sanitise/hidden/page.rs`; the other flags keep `blanked`'s exact gap
- The cover replaced by a box over each gap, where it is a plain filled shape over nothing that stays (the owner's call, 2026-12-18: a box as wide as the text tells its width too); elsewhere the exact gap, listed as `covered-text-width`

**Out of scope** (and which todo covers it)

- Ungating the op: [E12o](../ready/E12o-ungate-and-sdk.md)

## Tasks

- [x] Ungate the primitive and the layout, and drop `PlacedText` from `GATED` in `tools/xtask/src/since.rs` once it is public
- [x] Covered text through it, the cover replaced or the exact gap listed
- [x] Width-pair test: two files whose covered name differs in width strip to the same content

## Acceptance criteria

- [x] Covered text's width can't be read from what the strip leaves, or the report says it can; the other kinds keep their places

## Post-merge checks

None.

## Tests

- The width-pair test on a covered-text fixture; the sanitiser's existing suites

## Docs to update

- [E12 feature plan §3.2](../../plans/editor/e12-redaction.md#32-where-the-text-after-a-removed-stretch-goes): close #926 in the "As built" note

## Risks and open questions

- The WebAssembly base module's size once the layout ships in it

## Definition of done

- [x] Claimed: a small claim PR moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
