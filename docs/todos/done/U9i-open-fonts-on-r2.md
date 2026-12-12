# U9i — The whole open-fonts library, from an R2 bucket on the reader's origin

| Field | Value |
| --- | --- |
| ID | `U9i` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9c](./U9c-open-fonts.md) |
| ADRs | Amends [0011](../../decisions/0011-cloudflare-topology-and-privacy.md) §1 (a `main` script and `run_worker_first` for `/open-fonts/*` and `/open-fonts.json`) and §3 guarantee 6 (the mirror's files join the asset manifest's); follows [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) (licences) |
| Branch | `feat/u9i-open-fonts-on-r2` |
| PR title | `feat(web): the open-fonts library, from R2 on the reader's origin` |
| Size | L (400–800) |
| PR | [#1126](https://github.com/laudebugs/laminapdf/pull/1126) |

## Goal

[U9c](../done/U9c-open-fonts.md) offers the whole font when text is set in an open-source font the file holds only part of. Its mirror covers nine families, so a file set in Space Mono, say, gets no offer. The owner decided on 2026-12-10 to offer every open font Fontsource carries, from Lamina's own origin ([#1096](https://github.com/laudebugs/laminapdf/issues/1096)).

## Context

- **The library:** Fontsource lists 2,193 families. 2,181 are under OFL-1.1 or Apache-2.0, the licences [ADR 0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) allows for bundled fonts, which this todo applies to served ones too. The bucket would hold about 2 GB, WOFF only. Whole packages, both formats and their style sheets, would be about 3.9 GB, estimated from a sample of 119.
- **Why not the reader's build:** U9c's build copies each family's files into every deploy, about 2 MB a family. Workers static assets cap a deploy's file count, and the whole mirror is tens of thousands of files.
- **Why not a CDN:** fetching from jsDelivr, Fontsource's CDN or GitHub would tell a third party each person's IP address and their document's fonts, against [ADR 0011](../../decisions/0011-cloudflare-topology-and-privacy.md) guarantee 5 and [#1081](https://github.com/laudebugs/laminapdf/issues/1081).
- **Cost:** R2 storage is $0.015 a GB-month after 10 GB free; the desktop release buckets share that allowance. Downloads are free, and reads stay within the free 10 million a month behind Cloudflare's cache. About $0 to $0.10 a month.
- **Today's headers:** `apps/web/public/_headers` serves the fonts in every environment with a year-long immutable cache, `Cross-Origin-Resource-Policy: same-origin` and no `Access-Control-Allow-Origin`, so other sites can't use them in their pages. Worker responses don't get `_headers`, so the Worker must set these itself.
- **The asset manifest:** ADR 0011 §3 guarantee 6 says every request to the reader's origin is for a file in the build's asset manifest, and C4c's suite checks each request against it. The mirror's files aren't in the build, so the guarantee and the check must name them.

## Decisions

The owner decided on 2026-12-12:

- **The cut:** the 250 most popular families by monthly npm downloads of their `@fontsource/*` package (about 92% of all downloads, 248 of them under OFL-1.1 or Apache-2.0), not the whole library of 2,181. The bucket is `lamina-pdf-open-fonts`, created by the owner on 2026-12-12; staging reads the same versioned paths.
- **Lato and the other fonts that reserve a name:** allowed. U9c refused them because the reader saves a subset of the font inside people's PDFs. The [OFL FAQ](https://openfontlicense.org/ofl-faq/) says a font may be embedded in a document in full or as a subset, and that the restrictions on modifying and redistributing a font don't apply then; the mirror itself serves each file as Fontsource built it. The sync still refuses a licence other than OFL-1.1 or Apache-2.0, and a package whose integrity hash doesn't match.

## Scope

**In scope**

- **A sync job:** a scheduled workflow, weekly and by hand, that reads Fontsource's list of families and downloads each family's npm package at an exact version, checking the registry's integrity hash. It keeps families under OFL-1.1 or Apache-2.0 whose licence reserves no font name (U9c's check). For each it uploads the WOFF file of each face and subset, and the family's `LICENSE.txt`, under versioned paths. It writes the index the reader reads.
- **A manifest in the repository:** each family's version, integrity hash and licence. The sync opens a PR to change it, and the bucket changes only when that PR merges, so a person reviews every update as they review the lockfile today.
- **The Worker route:** `run_worker_first` for `/open-fonts/*` and `/open-fonts.json` on `lamina-pdf-web` and `lamina-pdf-web-staging`, answered from the bucket. The response carries today's headers: the year-long immutable cache for files, `Cross-Origin-Resource-Policy: same-origin`, no `Access-Control-Allow-Origin`, and the §4 security headers. Only `GET` and `HEAD` are answered.
- **Staging and production:** a bucket for each, or one bucket with the staging Worker reading the same versioned paths; say which and why.
- **The reader's build:** stops copying the nine families (U9c's `apps/web/plugins/open-fonts.ts` and its `@fontsource/*` devDependencies), once the bucket serves them.
- **The index:** the 250 families, fetched only when a subset font is picked, as today. If it grows past about 100 KB gzipped, split it, for example by first letter. *Measured (2026-12-12): the index of the 250 families is 67,881 bytes, 6,062 gzipped, so it isn't split. The slow-3G timing is not measured here: 6 KB is a fraction of a second even at 400 kbit/s, and the post-merge check on staging times it.*
- **ADR 0011:** amend §1: the reader's Worker has a `main` script that answers `/open-fonts/*` and `/open-fonts.json`, reads only the bucket, and sets its own headers. Amend §3 guarantee 6: the mirror's files, as the manifest lists them, are files the app may request.
- **C4c's request check:** it accepts a request for a file the mirror's index lists, and still fails on any other request.
- **Docs:** the privacy page, `packages/fonts/README.md`, `docs/agents/ci-and-release.md` (the sync job and its secret) and `docs/agents/layout.md`.

**Out of scope** (and which todo covers it)

- Anything outside the owner's cut: see Decisions.
- The 12 families under other licences: left out unless ADR 0019 is widened.
- The desktop reader: it has no mirror of its own. Serving it means allowing its Tauri origin alone; a todo of its own if wanted.

## Tasks

- [x] The sync job, the manifest and its first PR
- [x] The bucket or buckets, and the Worker route, on staging first
- [x] The reader reads the bucket's index; the build stops copying fonts
- [x] ADR 0011's amendment and C4c's request check, and the docs listed above

## Acceptance criteria

- [x] A file set in a subset of Space Mono offers the whole font in the edit-text inspector, and saving keeps the new letters in Space Mono (the e2e proves the path with Noto Sans, the fixture family; Space Mono itself is the post-merge check on staging)
- [x] Every request the reader makes for fonts goes to its own origin (the e2e network check)
- [x] A request for a font file with `Origin: https://example.com` gets no `Access-Control-Allow-Origin`, and the response carries `Cross-Origin-Resource-Policy: same-origin` (a test)
- [x] The sync refuses a package whose integrity hash doesn't match or whose licence isn't OFL-1.1 or Apache-2.0
- [x] A deploy uploads no font files

## Post-merge checks

On staging: the index loads (timed on a slow-3G profile, under 2 s), Space Mono's files download from the bucket, and the headers match the acceptance criteria.

## Tests

- Unit tests for the sync's licence and integrity checks, and the manifest's format
- A Worker test of the route's headers, methods and missing files
- The open-fonts e2e test, run against the Worker serving a small fixture bucket

## Docs to update

ADR 0011 §1, the privacy page, `packages/fonts/README.md`, `docs/agents/ci-and-release.md` and `docs/agents/layout.md`.

## Risks and open questions

- **The bucket and the token:** creating the bucket and giving the sync a token that can write only to it is an owner step. Ask for it in a GitHub issue; build and test against a local bucket meanwhile.
- **A family withdrawn from Fontsource:** keep its files, since saved documents may name it, and drop it from the index.
- **The first pick's wait:** measure how long the index takes to load on a slow 3G profile; split it if that passes 2 s.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [ ] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
