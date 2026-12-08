# D10a — Microsoft Store: the channel's rules and plan

| Field | Value |
| --- | --- |
| ID | `D10a` |
| Status | `ready` |
| Plan | [Desktop app §6 D10](../../plans/desktop-app.md#d10-microsoft-store) |
| Round / milestone | Round D (desktop) |
| Depends on | [D6d](../done/D6d-windows-signing.md) |
| ADRs | Amends [0014](../../decisions/0014-desktop-distribution.md) (a new section after §11), and [0008](../../decisions/0008-desktop-shell.md) §1 if the distribution line changes |
| Branch | `docs/d10a-microsoft-store-plan` |
| PR title | `docs(desktop): the Microsoft Store as a second install option (D10a)` |
| Size | S (docs only) |
| PR | — |

## Goal

The owner asked what shipping to the Microsoft Store takes, and on 2026-12-08 decided to ship (see the answers under Risks and open questions). This todo records those choices, writes the channel's rules into ADR 0014, and plans the build and the listing as round D10, the way [D8a](../done/D8a-mac-app-store-plan.md) did for the Mac App Store. It changes no code.

## Context

- [Desktop app plan, open question 1](../../plans/desktop-app.md#8-open-questions): the Microsoft Store is still open, and the plan lists it as a non-goal.
- [ADR 0014 §6](../../decisions/0014-desktop-distribution.md#6-signing-identities): Windows builds are signed through Azure Artifact Signing. There are two installers: a per-user NSIS installer, which the updater serves, and a per-machine MSI.
- [ADR 0014 §11](../../decisions/0014-desktop-distribution.md#11-the-mac-app-store-build): the Mac App Store build is the model. It is a separate build with no updater, signed for the store, uploaded by the release workflow.
- [D6d](../done/D6d-windows-signing.md) lists the Microsoft Store and MSIX as a non-goal. This todo reverses that for a later round only if the owner agrees.
- Microsoft's current documentation for Partner Center, MSIX and Win32 app submission. Check it during this todo and cite what the ADR relies on with its date: fees, certification rules and package requirements change.

## Scope

**In scope**

- The owner's choices, each recorded with its date: ship to the Store, submit the existing signed installer, open an individual Partner Center account.
- An ADR 0014 section for the channel: the packaging route and why, the build without the updater, how the Store signs the package, how versions map to the Store's four-part number, crash reports, and what the website's installers keep doing.
- Desktop plan round D10, with its to-dos and the answer to open question 1.
- The follow-on todos, written once the route is chosen: the Store build and its upload, then the listing and first certification.

**Out of scope**

- Any build, workflow or code change (the D10 todos that follow).
- Flathub and Snap (still open).
- The Store build's timing against the beta ([D7c](../ongoing/D7c-desktop-beta-release.md)): D10a states it, and the D10 todos carry it out.

## Tasks

- [x] Ask the owner the three questions in Risks and open questions, and record the answers with the date (answered 2026-12-08)
- [ ] Read Microsoft's current documentation for submitting an installer; note the date it was checked, and the fees, review rules and package requirements the ADR depends on
- [ ] ADR 0014: the Microsoft Store section (route, build, signing, versions, updater off, crash reports, listing owner)
- [ ] ADR 0008 §1: the distribution line points at the new section, if it changes
- [ ] Desktop plan: round D10, its to-dos, and the answer to open question 1; the non-goal line points at D10
- [ ] Todos D10b (the Store build and upload) and D10c (the listing and first certification), sized and chained

## Acceptance criteria

- [ ] ADR 0014 states the packaging route, the signing, the version mapping and the update path for a Store install, each with a source checked on a stated date
- [ ] The plan's round D10 lists the follow-on todos, and open question 1 names the Microsoft Store's answer
- [ ] `cargo xtask check docs` and `cargo xtask todos --check` pass, and every new link resolves

## Post-merge checks

None.

## Tests

None: docs only. `cargo xtask check docs` covers links, the todo graph and the generated files.

## Docs to update

The ADR, the desktop plan and its to-do list, and `docs/agents/decisions.md` (its summary of ADR 0014).

## Risks and open questions

Answered by the owner on 2026-12-08:

1. **Is the Microsoft Store worth shipping?** *Yes.* The website installers are signed already, but SmartScreen may warn on early downloads because a new certificate has no reputation yet (ADR 0014 §6). A Store install may avoid that warning; D10a checks Microsoft's documentation before the ADR says so. The cost is a second build to maintain.
2. **Which route?** *Submit the existing signed installer* from a stable versioned URL. This takes far less work than packaging the app as MSIX, which would need a packaging step beyond the NSIS and MSI targets, an app manifest, logo assets and a `.pdf` file association. The cost is that we stay responsible for the installer and its update path. D10b is sized for this route.
3. **Which Partner Center account?** *An individual account in the owner's name*, as for Azure Artifact Signing. Microsoft's page on opening a developer account (checked 2026-12-08) says the new onboarding flow has no registration fee for either account type; the legacy entry points (Partner Center, Xbox, Visual Studio) may charge, so the owner signs up through the Store developer marketing page. D10a checks which publisher name the listing must carry and records it.

Open technical questions to settle during the work:

- Whether the engine sidecar and the PDFium library run inside an MSIX package as a full-trust desktop app, and whether the file-system and networking behaviour the reader relies on is the same there.
- Whether the Store build can turn the updater off at build time. Today the only switch is the registry policy in ADR 0014 §1.
- Whether Store certification accepts the crash-report flow as it stands (consent first, then a send to our Worker).

## Definition of done

- [ ] Docs PR from a fresh worktree; `/writing-review` on the ADR and the plan
- [ ] Claimed: the work PR moved this file `ready/` → `ongoing/` in its first commit
- [ ] CI green
- [ ] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked
