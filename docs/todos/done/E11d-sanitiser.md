# E11d — Sanitiser ops with a report

| Field | Value |
| --- | --- |
| ID | `E11d` |
| Status | `done` |
| Plan | [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) |
| Round / milestone | Editor phase 6 (E11–E17) — M9 Advanced |
| Depends on | [E3f](./E3f-attachments-and-associated-files.md), [E5b](./E5b-comment-threads-and-review.md), [E7c](./E7c-content-ir.md), [E11a](./E11a-security-and-sanitisation-feature-plan.md), [E11b](./E11b-encrypt-on-write.md), [T2c](./T2c-reveal-command.md) |
| ADRs | Follows [0005](../../decisions/0005-document-model.md), [0006](../../decisions/0006-op-log-and-undo.md), [0007](../../decisions/0007-save-planner.md) |
| Branch | `feat/e11d-sanitiser` |
| PR title | `feat(ops): document sanitisation with a removal report` |
| Size | L (600–1,500) |
| PR | [#906](https://github.com/laudebugs/laminapdf/pull/906) |

## Goal

A sanitiser as a set of ops, each removing one category and reporting what it removed: hidden metadata (Info, XMP, `/PieceInfo`, thumbnails), comments, attachments (EmbeddedFiles, `/AF`, FileAttachment annots), scripts and active content (`/Names /JavaScript`, `/OpenAction` JS, `/AA`, Launch, SubmitForm, external refs, XFA), hidden layers and off-page content, and incremental history (via rewrite).

## Context

- **Design (Paper):** [G07 Sanitise](../../design/paper/sign-protect-redact.md#g07-sanitise). Build to match these screens; record any deviation in the area document ([Paper design plan §5](../../plans/paper-design.md#5-how-the-designs-are-used)).
- [E11 feature plan](../../plans/editor/e11-security-and-sanitisation.md): the ops, the save table (§5), the fixtures (§8) and the tests (§9) this todo follows
- [04 §11 PDF as an attack surface](../../research/pdf/04-interactive-security.md#11-pdf-as-an-attack-surface)
- [04 §13](../../research/pdf/04-interactive-security.md#13-implications-for-laminas-design) item 11 (`sanitize()` CDR)
- [06 §3 group G](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms)

## Scope

**In scope**

- Ops: `StripMetadata`, `StripAnnotations`, `StripAttachments`, `StripActiveContent`, `StripHiddenContent` (split into [E11h](../ongoing/E11h-strip-hidden-content.md); OCG-off content needs the E7c IR; off-page via CropBox), `Sanitise { categories }`; `categories` are `laminapdf.reveal/1`'s names ([T2c](../done/T2c-reveal-command.md)): `metadata`, `annotations`, `attachments`, `active-content`, `history` (the full rewrite); the `hidden-content` category moved to [E11h](../ongoing/E11h-strip-hidden-content.md)
- XFA in `StripActiveContent`: XFA forms carry their own scripts (`<script>` in the template packet, FormCalc and JavaScript) that ignore the AcroForm action dictionaries, so the op removes `/AcroForm /XFA` entirely (the stream or the packet array and every packet stream it references) and clears `NeedsRendering` in the catalog; the AcroForm fields, if any, remain as the static fallback. A dynamic XFA document (no usable AcroForm) is reported as `XfaOnlyContentRemoved` so the user knows the form will not render as before
- `SanitiseReport` (JSON + UI), each removed item named by the object number `laminapdf reveal` lists; stripping helper calls names the fields that lose their formatting (ADR 0021 §3)

**Out of scope** (and which todo covers it)

- The Sanitise dialog with presets and the report panel: [E11g](../ready/E11g-sanitise-dialog-and-report.md)

**Editor facts**

- **Operations shipped** ([06 §3](../../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms) IDs): `G.08` remove hidden metadata and comments; `G.09` sanitise embedded content; `G.10` remove attachments and scripts; `G.13` remove hidden layers/information moved to [E11h](../ongoing/E11h-strip-hidden-content.md)
- **Crates and packages:** `laminapdf-ops`, `laminapdf-model` (the disclosure scan), `laminapdf-save`, `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk`
- **`Op` variants:** the ops above (class `Document`, `requires_rewrite = true`)
- **`SaveConstraint`:** `RequiresRewrite`: a full rewrite, every earlier revision dropped. On signed files the constraint is `Conflict`: the UI names the signatures that will be invalidated and removed (ADR 0007 §3 override); order redact → rewrite → sign
- **Web vs desktop:** identical
- **Server features:** none (this PR adds no server feature; all processing stays on the device)
- **Capability-matrix rows to flip:** `G.08`, `G.09`, `G.10` → `round-trip` (core, pdf); `G.13` → `write` (core, pdf), now in E11h. The web and desktop columns flip in E11g

## Tasks

- [x] Ops (`StripHiddenContent` split into [E11h](../ongoing/E11h-strip-hidden-content.md), see below)
- [x] Report
- [x] The post-removal scan inside `Sanitise` and each strip op, failing the op with `sanitise-incomplete` (so nothing reaches the save)
- [x] Fixtures with every active-content location, including XFA forms with `<script>` in the template packet (`fixtures/sanitise/`, `tools/fixtures/sanitise.py`)

## Acceptance criteria

- [x] After `Sanitise(all)`, `laminapdf reveal --fail-on metadata,annotations,attachments,active-content,hidden-content,history` exits 0 on every sanitiser fixture (except `hidden-content` on `hidden-everything.pdf`, whose off layer stays and is reported as kept; E11h clears it)
- [x] Library parity ([full-editor §5](../../plans/full-editor.md#5-requirements-that-hold-for-every-round) req. 7): every new `Op` is exposed in `laminapdf` and `@laminapdf/sdk` in this PR, with rustdoc/TSDoc, a runnable example, tsify-generated TS types, and serde samples frozen in `fixtures/ops/v1/` (unknown ops and fields rejected, ADR 0006 §1, §6)
- [x] Every new op reports exactly one `ModificationClass` and `requires_rewrite` (ADR 0006 §1); a test per op runs `planner.would_violate(&op)` on the signed fixtures (no certification, DocMDP P1, P2, P3, FieldMDP lock) and asserts the verdict ([ADR 0007](../../decisions/0007-save-planner.md) §2), because a misclassified op is a security bug. Expected for the sanitiser ops (`requires_rewrite`): `Conflict` on every signed fixture
- [x] After `Sanitise(all)` a scan finds no JS, Launch, EmbeddedFiles, `/AA` or `/OpenAction` actions anywhere, and no `/XFA` entry in `/AcroForm` and no orphaned XFA packet stream (template, datasets, config) left in the file (test over fixtures, including a static and a dynamic XFA form with scripts)
- [x] Report lists every removed item

## Post-merge checks

None.

## Tests

- Active-content fixtures
- Scan tests

## Docs to update

- User help: sanitising
- [full-editor §E11](../../plans/full-editor.md#e11-security-and-sanitisation) and its §10 to-dos: tick what this PR completes and point the round's todo link at `done/`
- `docs/capabilities/manifest.toml` statuses (regenerated `docs/capabilities/README.md` via `cargo xtask capabilities`)

## Risks and open questions

- `StripHiddenContent` edits content streams and is the riskiest op; if it outgrows the PR, it splits out as E11h (plan §7)

## As built

- **Split.** `StripHiddenContent` and the `hidden-content` category moved to [E11h](../ongoing/E11h-strip-hidden-content.md): the four strip ops, `Sanitise`, the report, the SDK surface and the tests already passed the PR's size, and off-page text needs glyph widths, which only the `content-edit` build has. `hidden-everything.pdf` has an off layer, which stays and is reported as kept; `G.13` stays for E11h. Which hidden text E11h removes was decided by the owner in [#908](https://github.com/laudebugs/laminapdf/issues/908): off layers, off-page, low-contrast, tiny and covered text, never invisible text.
- **The scan runs in the op, not the save.** A residue fails the op, which rolls back; the save needs no check of its own, since the full rewrite keeps only what the trailer reaches. The tests run `reveal` on every saved fixture and scan its raw bytes and decoded streams for each removed marker.
- **A sanitise that removes nothing** still asks for the rewrite (`Document::rewrite_requested`, dropped by `cancel_rewrite`), so the file ends up one revision. A save after `StripMetadata` skips the save-time metadata stamp.
- **Unapplied Redact annotations stay** (warning `redaction-marks-kept`): decided by the owner [#907](https://github.com/laudebugs/laminapdf/issues/907).
- **`URI` and `GoToR` links** are removed with the active content, as the plan says; internal links stay.
- **Acceptance 1 and hidden content.** `reveal --fail-on …,hidden-content,…` exits 0 on every fixture but `hidden-everything.pdf`, whose off layer stays (the report says `hidden-content-kept`). Hidden-content removal is checked in E11h, which regenerates the fixture.
- **Review round (security).** The removals now walk every dictionary of every object, direct ones included, deciding what is an action from where it sits and resolving `/S`; chains are walked once per op and a chain past the limit counts as outward; popups go unless their parent stays; trailer keys the format doesn't define go; a second scan checks what the save writes; every walk is charged to a counted budget. The report lists triggers and deleted actions apart, carries field object numbers rather than names, and its warnings have codes and pages.
- **The file's ID.** The rewrite keeps `/ID[0]`, which stays the same across saves so signatures and caches recognise the file; it also links the sanitised file to its source. Kept on purpose; a candidate for E11g's dialog or the follow-up in #901.
- **Second review round.** Limits that count only work (one shared budget, charged per object, dictionary and array, failing as `sanitise-limit`, kind `limit`); internal action types whose target is another file or the web, and non-standard named actions, are outward (`Document::action_reaches_outside`, also in the disclosure scan); rich-media content goes; a metadata key's object is deleted only when the key was its one reference and it is what the key says; linear annotation removal; trailer entries kept across two ops in one transaction; an undone sanitise stops counting in the pending changes.
- **Embedded file specifications (third and fourth review rounds).** A file specification counts as embedded only when its `/EF` holds an `/F` or `/UF` stream whose own data isn't read from elsewhere (no `/F` on the stream). Beside an embedded copy, a file name stays internal only when it is a plain relative name: letters, marks, numbers, spaces, punctuation and symbols of any script, with no colon, percent escape, leading `~`, empty, `.`, `..` or space-padded segment, control or invisible format character (a joiner only inside a word), or lookalike separator or colon; anything else reaches outside (fifth and sixth rounds, after a deny-list missed `file:` names, `..` paths, escapes and invisible characters). Names in these checks (`/S`, `/FS`, `/Type`, `/Subtype`, `/N`) are read through references. Reference XObjects' `/Ref` and the `/Names /Renditions` tree go with the active content; the library's `Disclosure::active_holders` lists both, and `laminapdf reveal` counts them as active content without listing the holders ([#917](https://github.com/laudebugs/laminapdf/issues/917), a note for E11g).
- **External data and media (fifth review round).** A stream's `/F`, `/FFilter` and `/FDecodeParms` (data read from another file) go from every stream, and a movie annotation's `/Movie` goes when its movie is another file or on the web, each as `external-reference`; `Disclosure::active_holders` lists both. The check after the removals looks for them itself. A metadata strip fails when a stream a removed `/Metadata` key named is still in use elsewhere, unless the stream is typed as something else (an image, a form, a font file) and its first 64 KiB don't read as XMP or RDF; the type decides without decoding, and a stream that can't be decoded fails closed. Target checks find each object's strongly connected component with Tarjan's algorithm, so every object is walked once and a component's members share its root's verdict; a random-graph oracle test checks the verdicts against plain reachability. The disclosure scan's checks are bounded, failing closed. Reveal's holder scan stops at depth 32, so a `/Renditions` tree nested deeper than that isn't listed; the strip still removes it (accepted).
- **Accepted, fail closed (sixth review round).** A target check that reaches its object or depth cap caches a yes for the objects it was walking, so a later, shallower check of one of them can answer yes too: order-dependent, never a wrong no. PDF 2.0 `DestOutputProfileRef` `/URLs` and OPI `/F` file specifications aren't covered yet; both are in [#917](https://github.com/laudebugs/laminapdf/issues/917).
- **Deferred tests** (E11 plan §9): fuzz over the sanitiser fixtures, the pdf.js differential and veraPDF, in [#912](https://github.com/laudebugs/laminapdf/issues/912). Text extraction before and after is tested here. A committed JSON schema for `laminapdf.sanitise/1` waits for a CLI command that prints the report (E11g exports it; ADR 0031 covers CLI reports).

## Definition of done

- [x] Claimed: the work PR's first commit moved this file `ready/` → `ongoing/` on `main` (Status `ongoing`, links updated) before work started
- [x] Work PR opened from a fresh worktree; **PR** field filled in
- [ ] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings)
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
