# E11f — Protect dialog and encryption inspector

| Field | Value |
| --- | --- |
| ID | `E11f` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E11b](./E11b-encrypt-on-write.md), [E11c](./E11c-remove-security.md) |
| ADRs | Follows [0010](../../decisions/0010-platform-adapter.md), [0011](../../decisions/0011-cloudflare-topology-and-privacy.md) |
| Branch | `feat/e11f-protect-dialog` |
| PR title | `feat(ui): the Protect dialog and the encryption inspector` |
| Size | XL (> 800): the remove-protection dialog, its command and its e2e add an estimated 250 lines to the Protect dialog's L; split the remove dialog into a todo of its own if the PR outgrows review |
| PR | [#939](https://github.com/laudebugs/laminapdf/pull/939) |

## Goal

The screens for E11b's encryption and E11c's removal: the Protect dialog's Password tab, the remove-protection dialog (moved from E11c: decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done), the status-bar security item, and the inspector panel that shows how a file is protected. Opens the web and desktop columns of G.01 to G.05 and G.11.

## Context

- **Design (Paper):** [G06 Protect](../../design/paper/sign-protect-redact.md#g06-protect), with G06-remove-security (`G06-remove-security.dc.html`: the summary, the **Permissions password** field, the rewrite note, **Change passwords or limits…**). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md) §2.1 (passwords, permissions mapping), §5 (the signed-file rows) and §6 (the shells)
- [E11b](../done/E11b-encrypt-on-write.md): the `SetEncryption` op, `encryption_info()` and the permission reasons this PR draws
- [E11c](../done/E11c-remove-security.md): `RemoveEncryption`, the `owner-password-required` check and `authenticateOwner`, which the remove dialog calls

## Scope

**In scope**

- The Protect dialog (Password tab): open password and confirmation with show/hide toggles, the permissions password, the Printing select and the allowed-actions checkboxes (the plan's §2.1 table), "Also encrypt the title, author and other document information", the honest note that the limits are advisory
- The signed-file notice and the **Save a protected copy…** and **Remove signature and protect** actions (plan §5)
- The PDF/A notice and **Remove the PDF/A claim and protect** (plan §3)
- The status-bar security item and the encryption inspector panel (handler, revision, cipher, key length, permissions, which password opened the file; no key material)
- The `security.protect` command, its place on the Edit toolbar and in the palette, and its phone large-detent sheet
- Help page: protecting a PDF and removing its protection
- Letting an encrypted file take edits in the viewer (E11b made saving keep the protection, and left the viewer's block, `edit.blocked.encrypted`, for this todo): the worker keeps the password while the document is open, so a text-capable copy can reopen and the copies the render backend draws from open; the web and desktop shells keep the user and owner passwords out of every log; the desktop engine passes a `getrandom` seed on every save it writes (the web SDK already draws one from `crypto.getRandomValues`; without a seed a save that encrypts fails with `encryption-no-entropy`), and the same permission gating E11b built for Comment mode (`Forbidden`) extends to the other modes: Edit contents (bit 4), Organise (bit 11) and Fill & Sign (bit 9)
- Moved from E11c (decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done): the remove-protection dialog (G06-remove-security: the summary, the **Permissions password** field checked with `authenticateOwner`, the rewrite note, **Change passwords or limits…**, **Remove protection**) and the `security.remove-protection` command, since they need the edit block lifted above. [E11c](../done/E11c-remove-security.md) shipped `RemoveEncryption`, the authorisation check and the SDK calls; the capability row `G.05` then flips to `round-trip` (web, desktop) here
- Asking for the permissions password when a page copy fails with `owner-password-required` (extract, split, merge, insert from a restricted file): `authenticateOwner` on the open document, or `addSource` again with the password to re-authorise a held source in the session, then retry ([#904](https://github.com/laudebugs/laminapdf/issues/904))

**Out of scope** (and which todo covers it)

- The Certificates tab: [E11e](../ready/E11e-public-key-security.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.01`, `G.02`, `G.03`, `G.04`, `G.05`, `G.11` (the screens)
- **Crates and packages:** `@laminapdf/ui`, `apps/web`, `apps/desktop`
- **`Op` variants:** none new
- **`SaveConstraint`:** as E11b's; this PR draws the strips the plan's §5 names
- **Web vs desktop:** identical; passwords stay in the worker and never reach a log, a toast or an error message
- **Server features:** none
- **Capability-matrix rows to flip:** `G.01`, `G.02`, `G.03`, `G.04`, `G.05` → `round-trip` (web, desktop); `G.11` → `read` (web, desktop)

## Tasks

- [x] The dialog and its validation states (passwords don't match, empty)
- [x] Lift the viewer's block on encrypted files and gate the other modes by their permission bits
- [x] The signed-file and PDF/A notices and their actions
- [x] The status-bar item and the inspector panel
- [x] The command, toolbar button, palette entry and phone sheet
- [x] Playwright and WebdriverIO scenarios; axe on each screen
- [x] The remove-protection dialog, **Change passwords or limits…** and `security.remove-protection` (moved from E11c, [#899](https://github.com/laudebugs/laminapdf/issues/899))
- [x] Help page

## Acceptance criteria

- [x] A person can protect a file with each password and each permission, save, reopen it with the right password and see the inspector's facts; the wrong password fails
- [x] The dialog never shows or logs a password outside its own fields; a test greps the page, the console and the toasts for the fixture passwords
- [x] The signed-file notice names each signature; **Save a protected copy…** leaves the original untouched
- [x] Every control is reachable and named by keyboard and screen reader (axe clean); the note that bit 10 stays on is in the dialog
- [x] A person can remove a file's protection: opened with the permissions password, with no field; opened with the open password, after typing the permissions password, whose mismatch shows "That password doesn't match" and changes nothing; the saved file opens with no password

## As built

- **Acceptance, as tested.** The web e2e (`apps/web/e2e/protect.e2e.test.ts`, Chromium, Firefox and WebKit) protects with both passwords and three limits, saves, refuses a wrong password, opens with the right one and reads the panel; Vitest maps every control of the §2.1 table (`packages/ui/test/protect.test.ts`). The password check greps the page with every attribute, the console of the page and its workers, the toasts (in the page), every request's address and body, local and session storage, every IndexedDB record and the saved files; a `console.info` of a password put in the flow or in the worker fails it in all three browsers. The desktop's WebdriverIO scenarios (`apps/desktop/e2e/specs/protect.e2e.ts`) run in the full lane only.
- **The signed-file notice** names each signature on the web (field, signer and day from the file, unchecked); the desktop names their kind only ([#947](https://github.com/laudebugs/laminapdf/issues/947)).
- **#904** is done in the web reader (Insert, Replace, Merge, Split, Extract); the desktop's half, with the engine's merge that loses an owner authentication, is [#946](https://github.com/laudebugs/laminapdf/issues/946).
- **Limits enforced, not only shown.** The worker and the desktop engine refuse an op the file's permissions forbid with `edit-forbidden` until the permissions password is given (`fixtures/security/op-permissions.json` pins which bits each op needs, by its args where they decide: a sign into a new field needs bits 4 and 6, `removeXfa` bit 4; read by tests on both sides, and by Organise through `viewer.edits.forbids`); a restarted web worker replays under the reopened file's limits, so edits the permissions password allowed are reported lost, as on the desktop; Edit mode's press, drag, Delete, arrows, drop and paste, Organise's Delete, keys, drags and menus, Merge into the open document and the comment layer's drags and Delete stop first and say why. **Enter the permissions password…** (panel, palette, the refusal's toast, the desktop's File menu) lifts the limits without changing the file. Document properties opens read-only when bit 4 forbids changes; the bookmarks and attachments panels' controls aren't gated yet ([#953](https://github.com/laudebugs/laminapdf/issues/953)), though the worker refuses their edits.
- **Pending protection.** The status item and the panel say what the next save writes first (Protected when saved, Protection changes when saved, Protection removed when saved, with its limits), and Change passwords or limits… starts from a protect waiting for the save. The worker keeps the newest protect the 500-step depth limit dropped; the desktop engine keeps the protects since the last save, so undo and redo of protects work on both (`EditCall::RedoProtection`, protocol 18).
- **Password managers.** Every password field has `autocomplete="off"` and the ignore attributes of 1Password, LastPass, Bitwarden and Dashlane, rather than `new-password`, which made browsers offer to generate and save one. A browser may still offer to save what was typed; the page never keeps it. The reader's password prompt and the Insert/Merge file cards are uncontrolled too, so no password is in React's state or the input's `value` attribute; Insert and Merge keep a preview's password in a private field of the documents controller until the preview closes.
- **Deferred from E11b**, not built here: `Restriction::Permissions` and the veraPDF bit-10 check ([#952](https://github.com/laudebugs/laminapdf/issues/952)).
- **Desktop tests.** WebdriverIO (full lane) protects and reopens, removes with a wrong then the right permissions password, and shows the signed-file and PDF/A notices; its Printing helper sets the select's value and sends `change` (the desktop WebDriver can't pick an `<option>`), so it proves the engine's path, not a person picking. Save a protected copy… and redo of an undone protect are covered by the engine's process tests and `desktop-edits.test.ts`, not WebdriverIO (Protect saves at once, and the copy's save dialog is native). The desktop scenarios scan the page's HTML for the passwords, not the console, the main process's log or the engine's stderr, which WebdriverIO doesn't reach.
- **New API:** `doc.cancelEncryption()` (façade, WASM, SDK), the viewer's `documentSecurity` (with `pendingProtection`), `authenticateOwner`, `signatureNames`, `EditSession.permit`, `SourcePreview.copyLimited`, the annotation layer's `frozen` option; error codes `edit-forbidden` and `protection-pending`; the desktop engine's `EditCall::Security`, `AuthenticateOwner`, `CancelEncryption`, `RedoProtection`.
- **Budgets.** The web reader's startup script grew by about 1.1 KB (`apps/web/size-budget.json`); the desktop engine by 23,362 bytes stripped and gzipped (getrandom and the security calls; still no content editing), and by 4,533 more in the first review's round (the refusals, the kept protects and the pending protection). The WASM modules grew by `cancelEncryption` only; their budgets are the owner's call from CI.
- **Deviations from Paper G06** are in the [area document](../../design/paper/sign-protect-redact.md#g06-protect). The gallery's screenshots weren't taken (its update run times out on this machine and no workflow runs it).
- **Follow-ups:** [#946](https://github.com/laudebugs/laminapdf/issues/946), [#947](https://github.com/laudebugs/laminapdf/issues/947), [#948](https://github.com/laudebugs/laminapdf/issues/948), [#952](https://github.com/laudebugs/laminapdf/issues/952), [#953](https://github.com/laudebugs/laminapdf/issues/953).

## Post-merge checks

None.

## Tests

- Vitest for the dialog state and the permission mapping
- Playwright and WebdriverIO: protect, save, reopen; the signed-file path
- Playwright (plan §9): remove, with and without the permissions password; a wrong permissions password

## Docs to update

- User help: protecting a PDF and removing its protection
- [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) and its §10 to-dos
- `docs/capabilities/manifest.toml` statuses (regenerated via `cargo xtask capabilities`)

## Risks and open questions

- None known beyond the round's risks in the plan

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
