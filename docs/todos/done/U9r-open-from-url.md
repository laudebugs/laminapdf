# U9r — Open a PDF from a web address: the command palette and a pasted link

| Field | Value |
| --- | --- |
| ID | `U9r` |
| Status | `done` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [C4c](./C4c-remote-files-encryption-privacy.md) |
| ADRs | Follows [0011](../../decisions/0011-cloudflare-topology-and-privacy.md) (the address stays in the fragment; the browser asks the site directly) and [0021](../../decisions/0021-pdf-javascript-policy.md) (nothing in a document runs) |
| Branch | `feat/u9r-open-from-url` |
| PR title | `feat(web): open a PDF from a web address, from the command palette or a pasted link` |
| Size | M |
| PR | [#1129](https://github.com/laudebugs/laminapdf/pull/1129) |

## Goal

On 2026-12-12 the owner asked how to open a PDF by its address and found there is no way but writing `#url=…` by hand: the `file.open-url` command exists in the catalogue, but the web app never registers its action, so the palette hides it ([C4c](../done/C4c-remote-files-encryption-privacy.md) lists the form under "Not built"). The owner decided, from [a design they reviewed](#decisions), that the home page gets no address field or button. There are two ways in: the command palette's **Open from URL** (with a shortcut), and pasting a link into the home screen's drop zone.

## Decisions

The owner decided on 2026-12-12:

- **No field or button on the home page.** The home screen changes in one line ("or paste a PDF or a link with ⌘V") and in what it shows after a link is pasted.
- **Pasting a link asks once.** A pasted `https://` link makes the drop zone say "Open q3.pdf from example.com?" with **Open** (Enter) and **Cancel** (Esc), because opening it sends a request to that site, which a pasted file never does. Nothing is requested until Open.
- **The command has a shortcut:** ⌘⇧L (Ctrl+Shift+L). It was tried in Chrome only; Safari on macOS is believed to use ⌘⇧L for its sidebar, and Firefox is unchecked (see Risks).
- **Web files are checked strictly:** a file from a web address with no `%PDF-` in its first 1,024 bytes is refused. A local file keeps today's tolerance.

## Context

- `packages/ui/src/commands/reader-commands.ts`: `file.open-url`, a delegated command with `args: urlArgs()` and no action in the web app, which hides it (`registry.ts`: a delegated command without an action is hidden)
- `packages/ui/src/commands/args.ts`: `parseUrl` and `urlArgs`, the palette's field for the address
- `packages/ui/src/reader/open-drop-zone.tsx`: the home screen's drop zone, which takes drops and pastes of files
- `apps/web/src/open/`: `#url=` opens a remote file (`watch.ts`, `navigation.ts`, `url-fragment.ts`'s `fragmentFor`); the address stays in the fragment
- `packages/viewer/src/source/http-range.ts`: `HttpRangeByteSource.open`, the remote file's source; its fetch sends no cookies or referrer
- `packages/ui/src/reader/repair.tsx`: `RemoteFailure`, the page for a link that can't be opened
- Error code `not-pdf` ("the input does not look like a PDF at all") already exists

## Scope

**In scope**

- `file.open-url` works in the web reader: the palette takes an address in its own field, previews "Open q3.pdf from example.com", and opens it as a `#url=` link does (history, the unsaved-changes guard and the error pages are the existing ones); it has the shortcut
- A pasted link, alone on the clipboard, on the home screen: the drop zone asks once; `http://` links get the secure-address message and a *Try https:// instead* action; a copied file still wins; nothing happens in a text field or with a document open
- The check for web files: `%PDF-` within the first 1,024 bytes, else `not-pdf`; a response typed as HTML stops at once without downloading the page, and says it is a web page
- Two messages on the existing remote failure page: "That address is a web page, not a PDF", "That file isn't a PDF"
- The drop zone's line, the palette command's words and the design language's entries

**Out of scope**

- An address field or button on the home page (decided against)
- Dropping a link onto the window (the same path, left for later)
- The desktop reader, which has no remote opening (`canOpenUrl` is false there)

## Tasks

- [x] `file.open-url`: the web app's action, the palette's preview line and https-only message, the shortcut
- [x] The drop zone: the link paste, the ask-once state, the `http://` case, the new line of copy
- [x] The check in `HttpRangeByteSource`: header, content type, early stop for a web page
- [x] The two new messages on `RemoteFailure`, and `app.tsx`'s mapping from `not-pdf`
- [x] Tests, docs and the design language

## Acceptance criteria

- [x] In the palette, "url" finds **Open from URL**; Enter turns the palette into the address field; Enter on a valid address opens the document and the address bar holds `#url=…`
- [x] Pasting `https://example.com/a.pdf` on the home screen shows the question and requests nothing; Open opens it, Cancel restores the drop zone (an e2e test counts the requests to the host)
- [x] A link to an HTML page says "web page" and a link to a text or script file says "isn't a PDF"; neither is shown, saved or run; a response typed `text/html` is not downloaded whole
- [x] A real PDF served as `application/octet-stream` opens
- [x] `http://` links are refused in the palette and on paste with the secure-address message

## Post-merge checks

On staging: open a PDF from a public address by the palette and by paste; paste an HTML page's address and read the message.

## Tests

- Unit: link detection from clipboard text, `parseUrl`, the viewer's check with a fake fetch (header, type, early stop, octet-stream, redirects)
- UI browser tests: the drop zone's states and keys, the palette's field, axe
- e2e (`remote.e2e.test.ts`'s fixture host): palette flow, paste flow with Open and Cancel, a web page, a script, a real PDF as octet-stream

## Docs to update

The design language (the home screen's drop zone, the palette's address field), `docs/agents/commands.md` (the shortcut) and the todo C4c's "Not built" note is left as history.

## Risks and open questions

- **A site that blocks ranged requests:** the owner found a site (a page builder's file host) that refuses the permission check a `Range` header needs and exposes only `Content-Length`. When the ranged probe fails at the network level, the source tries once more with a plain download, so the file opens after the whole of it arrives (capped at 256 MiB, with the same PDF check). An HTTP error or one of the reader's own refusals is not retried.
- **The shortcut:** ⌘⇧L works in Chromium (the e2e test presses it). Safari on macOS is believed to keep it for Show Sidebar, and Firefox and Windows are unchecked. If a browser reserves it, remove the shortcut from `openUrlCommand` and say so here; the command stays in the palette.
- **Redirects:** a link that redirects asks the site it names, and the bytes may come from the host it redirects to. The question names the first host only; no redirect test exists yet.
- **A server that ignores Range:** the whole body arrives with the first answer. The HTML stop and the first-chunk `%PDF-` check end the download early; the existing 256 MiB cap stays for the rest.
- **Content types:** a real PDF is often `application/octet-stream` or no type at all, so only HTML is refused on type; everything else is decided by the header.

## Definition of done

- [x] Claimed: the work PR, opened from a fresh worktree, moved this file `ready/` → `ongoing/` in its first commit (Status `ongoing`, **PR** field filled in, links updated, board regenerated) before the work
- [x] The change follows the guidelines that apply to it: [maintainability](../../guidelines/maintainability.md) for code, [docs writing](../../guidelines/docs-writing.md) and [examples](../../guidelines/examples.md) for what readers see
- [x] `/code-review` process followed (findings and fixes recorded in commit messages; second review if > 6 findings), with the `/write-readable-code` readability review beside it, and `/writing-review` on the PR's prose ([git workflow §7](../../guidelines/git-workflow.md#7-review-and-merge-process))
- [x] CI green
- [x] This file moved `ongoing/` → `done/` in the work PR (Status `done`), links to it updated, plan to-dos ticked, board regenerated
