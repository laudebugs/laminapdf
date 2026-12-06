# W3h — Docs titles and descriptions that match the questions people ask

| Field | Value |
| --- | --- |
| ID | `W3h` |
| Status | `done` |
| Plan | [Discoverability §5](../../plans/discoverability.md#5-todos) |
| Round / milestone | Round W (website), W3 discoverability |
| Depends on | [W3e](./W3e-search-engine-registration.md), [W3g](./W3g-choosing-a-pdf-library.md) |
| ADRs | None |
| Branch | `docs/w3h-docs-titles` |
| PR title | `docs: page titles and descriptions for the questions people ask` |
| Size | S–M (front matter across the docs pages) |
| PR | [#1016](https://github.com/laudebugs/laminapdf/pull/1016) |

## Goal

Search engines match a page's title and description against the query, and answer engines quote the description. Many docs pages are titled by Lamina PDF's own feature names ("Save a PDF") rather than the question a newcomer types ("Edit a PDF in TypeScript without breaking signatures"). This todo goes through every guide and recipe, writes each title and description for the question the page answers, and keeps them true to the page.

## Context

- [Discoverability research §1 and §4](../../research/discoverability/search-and-answer-engines.md#1-search-engines-are-still-the-entry-point-for-ai-answers).
- Search Console's queries report (W3e), once it has data: the queries that already show the pages.
- [Docs writing guideline](../../guidelines/docs-writing.md).

## Scope

**In scope**

- Titles (the `<title>` and the sidebar label may differ; Starlight's `head` or `title` front matter) and descriptions of guides, recipes and troubleshooting pages.
- Redirects for any page whose path changes (`astro.config.mjs` already keeps a list).

**Out of scope**

- New pages, apart from what W3g adds.

## Tasks

- [x] List each page with its current title and description, the question it answers, and (when W3e has data) its queries.
- [x] Rewrite; name the language or runtime where the question does ("in TypeScript", "in Rust", "in the browser").
- [x] Keep descriptions under about 160 characters and true to the page.

## Acceptance criteria

- [x] Every guide and recipe has a description that names the task and the language it covers.
- [x] No path changes without a redirect.

## As built

- Guides name the task and the language ("Extract text and Markdown from a PDF in TypeScript and Rust"), or the one runtime the guide is for ("Show a PDF in a web page with a JavaScript viewer"). Two would pass 60 characters with the language, where search results cut titles off, so they leave it to the description: "Generate multi-page PDFs with flowing text and tables" and "Find hidden text and covered-up redactions in a PDF".
- Recipes name the task with "PDF" in it ("Crop PDF pages", "Convert Markdown to PDF") and leave the language to the description, so their titles stay short.
- A recipe whose guide covers the same ground names what it builds ("Create an accessible PDF/UA sales report"), so the two pages don't compete for one query.
- Every guide's and recipe's description names the task and the language, under 160 characters; the extraction troubleshooting page's description gained its languages too.
- The sidebar labels, set in `apps/docs/plugins/sidebar.mjs`, keep their short names. No path changed, so no redirect was needed.
- Search Console had no query data this session could read, so the titles follow the questions each page answers; the post-merge check compares them with the queries.

## Post-merge checks

- [ ] Search Console's queries and click-through for the changed pages after four weeks, noted in the plan.

## Tests

The docs build and `check docs-prose`.

## Docs to update

The [discoverability plan](../../plans/discoverability.md).

## Risks and open questions

- Titles written for search can read worse in the sidebar; keep the sidebar labels short.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
