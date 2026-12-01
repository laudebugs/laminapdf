# E11c — Remove security with authorisation and change passwords

| Field | Value |
| --- | --- |
| ID | `E11c` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11b](./E11b-encrypt-on-write.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e11c-remove-security` |
| PR title | `feat(save)!: remove or change document security` |
| Size | L (about 2,700 changed lines with both review rounds; estimated S) |
| PR | [#898](https://github.com/laudebugs/laminapdf/pull/898) |

## Goal

Remove encryption (or change passwords/permissions) after authenticating with the owner password (or user password when it grants full rights, per E11a policy), as a full rewrite so no old encrypted/plaintext revisions survive.

## Context

- **Design (Paper):** [G06 Protect](../../design/paper/sign-protect-redact.md#g06-protect). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md): the ops, the save table (§5), the fixtures (§8) and the tests (§9) this todo follows
- [04 §7.5 User vs owner passwords](../../research/pdf/04-interactive-security.md#75-user-vs-owner-passwords-why-owner-only-protection-isnt-security)

## Scope

**In scope**

- The core's authorisation check also for `SetEncryption` over an encrypted base, which E11b leaves open: a file opened with a restricted user password can't be re-saved with new limits (`owner-password-required`)

- `RemoveEncryption` op with authorisation check
- `authenticate_owner`: the permissions password given after opening, as the remove dialog asks for it

**Out of scope** (and which todo covers it)

- The UI flow (the remove-protection dialog, **Change passwords or limits…**, `security.remove-protection`): [E11f](../ready/E11f-protect-dialog-and-inspector.md), which lifts the reader's block on editing encrypted files that the flow needs (owner notice: [#899](https://github.com/laudebugs/laminapdf/issues/899))

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.05` remove security with authorisation
- **Crates and packages:** `laminapdf-syntax`, `laminapdf-cos`, `laminapdf-ops`, `laminapdf-save`, `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk`
- **`Op` variants:** `RemoveEncryption` (requires rewrite, barrier)
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `G.05` → `round-trip` (core, pdf); web and desktop flip in [E11f](../ready/E11f-protect-dialog-and-inspector.md)

## Tasks

- [x] Op
- [x] Authorisation
- ~~UI~~: moved to [E11f](../ready/E11f-protect-dialog-and-inspector.md)

## Acceptance criteria

- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for `RemoveEncryption` (`requires_rewrite`): `Conflict` on every signed fixture
- [x] Output has no `/Encrypt` and no earlier revision (single xref section test)

## Post-merge checks

None.

## Tests

- Round-trip

## Docs to update

- User help: security
- [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- **The UI flow moved out (owner notice: [#899](https://github.com/laudebugs/laminapdf/issues/899); if the owner reverses it, this todo returns from `done/`).** The reader blocks every edit of an encrypted file (`edit.blocked.encrypted`) until [E11f](../ready/E11f-protect-dialog-and-inspector.md) lifts the block, so a remove dialog here would have no document to apply the op to and couldn't be tried in the built app. This PR ships the core and library half: `RemoveEncryption`, the check, `authenticate_owner` and the SDK calls. E11f's scope now lists the remove dialog, the change hand-off and the `security.remove-protection` command, and G.05 flips to `round-trip` for `core` and `pdf` only; web and desktop flip in E11f.
- **The permissions password after opening.** The plan gives `RemoveEncryption` no payload and has the dialog authenticate the owner password against `/O`. That is `Document::authenticate_owner` (`authenticateOwner` in the SDK): it unlocks the handler again and must find the owner password and the same file key, so a crafted `/OE` that unwraps another key is refused. The password is not kept.
- **`with_remove_encryption` is held to the check.** Every writer chooses its encryption in `Seal::choose`, which now refuses to drop or replace the protection of a file whoever opened it may not change. `SaveOptions::with_remove_encryption` (SDK `removeEncryption: true`) therefore needs the owner password too, as the plan's "a check the core makes… never the UI's" reads. `corpus/enc.pdf` (empty user password with limits, owner password unknown) can no longer be saved decrypted; the round-trip suite now expects `owner-password-required` there and covers the decrypt path with `encrypted/r6-aes-256-empty.pdf` and `signed/signed-encrypted.pdf`, whose empty passwords allow everything. Also recorded on #899.
- **A latent PDFex gap closed.** `IncrementalWriter` with `with_remove_encryption` on an encrypted base used to append plaintext objects to the encrypted file. It now refuses with `requires-rewrite`, before writing anything.
- **The check stops naive edits, not a determined holder of the user password.** For R5 and R6 the full-rights test needs a `/Perms` entry that is present and agrees with `/P`, and a save that keeps the encryption carries the verdict through the rebase instead of reading `/P` again; R2 to R4 hash `/P` into the key, so an edited `/P` doesn't open. But whoever holds an R6 file's user password holds its file key, so they can forge a matching `/Perms`, or a new `/O` and `/OE` that unwrap the same key, and then pass the check. That is inherent in the standard security handler (research 04 §7.5): the permission bits are advisory, and so is this check against such a person.
- **Breaking change.** `removeEncryption: true` (`SaveOptions::with_remove_encryption`, released since 0.2.0) now refuses, with `owner-password-required`, callers that opened the file with a user password that restricts anything; before, it went through. The plan (`doc.plan`) reports the same refusal. `SetEncryption` over an encrypted base is held to the same check, but it was added in E11b and is not released yet, so that part breaks nothing.
- **Copying pages out of a protected file (review rounds 2 and 3; Proposed, pending owner decision, [#900](https://github.com/laudebugs/laminapdf/issues/900)).** These paths wrote a document with no `/Encrypt` from a protected one, whoever opened it:
  - `extract_pages`, `export_ranges`, `split` and the export job;
  - `MergeDocuments`, `InsertPagesFrom` and `ReplacePages` from a source, with `Document::merge` and the merge job;
  - `AddContentObject`'s `Form`, and the façade's `page_at`;
  - the comment summary's drawn pages.

  They now refuse with `owner-password-required`, or the summary falls back to a list, when the file's `may_change_security()` is false. The exception is a `/P` that grants copying: bit 5, read through `laminapdf_cos::Document::may_copy_out`, with a matching `/Perms` at R5/R6. Round 2 let bit 11 (assembly) allow merges. Round 3 took that back: a single-file merge copies the whole file out, and assembly is about restructuring the file itself.
  - The target's protection is not examined. A file inserted into itself through its own bytes is refused too.
  - `add_source` with the permissions password lifts the limit of a source first added with its open password.
  - This breaks released behaviour: these calls exist since 0.3.0.
  - The round-trip suite's extract and split cases refuse exactly `corpus/enc.pdf`. No other test or corpus file relied on the old behaviour.
  - Only these page copies are checked. Text extraction, Markdown, chunks and the viewer's copy layer are not.
- **Follow-ups found by the third review.** [#901](https://github.com/laudebugs/laminapdf/issues/901): an R2–R4 file without `/ID` saved with its encryption kept can't be opened again. [#902](https://github.com/laudebugs/laminapdf/issues/902): passwords held for a document's lifetime in `OpenOptions`, `MergeInput` and JavaScript aren't wiped. The cos document's own copy of the open password now is. [#903](https://github.com/laudebugs/laminapdf/issues/903): a page placed as a form can't take the permissions password (extract the page first). [#904](https://github.com/laudebugs/laminapdf/issues/904): the web, desktop and UI flows for `owner-password-required` on page copies, now in E11f's scope.
- **Interop.** PDFium and pdf.js opening a removed file with no password run in the round-trip lane on the `-decrypt` cases: `encrypted/r6-aes-256-empty.pdf` (an empty user password that allows everything, added to the suite) and `signed-encrypted.pdf` with both overrides. They were not run locally.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated

## Outcome

- WASM budgets raised for the owner check, owner-only authentication, the copy-out gates and `zeroize` ([ADR 0016 §6](../../decisions/0016-package-design.md#6-budgets-per-module)). CI measured, gzipped, at d03bdd658: base 1,369,951, extract 2,336,316 and text 2,786,559, and text 2,787,493 at a7b28de59 after the later review fixes. The budgets are now 1,370,500, 2,336,900 and 2,788,000.
- Round-trip suite cost: the AES-256 fixture `r6-aes-256-empty.pdf` ran every family's op matrix, and each open of it runs the R6 hash. On windows-arm64 that roughly doubled the op families' times (import 15.7 s on `main` to 28.9 s here, metadata 16.9 s to 29.6 s, page order 20.7 s to 42.0 s), and the content cases (89–94 s on `main`) passed nextest's 120 s limit. The fixture now runs in the metadata family only, and the content family is split in two (`Content` and `PageMarks`). Locally the content cases dropped from 25.9 s to 15.9 s, plus 8.0 s for the page marks.
