# U9s — Recent web addresses on the home screen, and the question for a link with no file name

| Field | Value |
| --- | --- |
| ID | `U9s` |
| Status | `ongoing` |
| Plan | [UI/UX §6, U9](../../plans/ui-ux.md#u9-menus-themes-and-fonts-from-the-december-review) |
| Round / milestone | Round U (UI/UX) — U9 Menus, themes and fonts |
| Depends on | [U9r](../done/U9r-open-from-url.md) |
| ADRs | Amends [0011](../../decisions/0011-cloudflare-topology-and-privacy.md) §2 and guarantee 9 (an opened web address may be kept on the device, in the recent list) |
| Branch | `feat/u9s-recent-links` |
| PR title | `feat(web): list opened web addresses under Recent` |
| Size | M |
| PR | [#1131](https://github.com/laudebugs/laminapdf/pull/1131) |

## Goal

A PDF opened from a web address appears in the home screen's Recent list, so the person can open it again with one press. Today ADR 0011 keeps every address out of storage, so a linked document leaves nothing behind and has to be found and pasted again.

A pasted link whose address names no file asks "Open www.example.com from www.example.com?", which repeats the host. It should ask "Open the page at www.example.com?".

## Decisions

The owner decided on 2026-12-12:

- **Keep opened addresses, clearable.** ADR 0011 is amended: an address the person opened is kept on this device in the Recent list, under the same Settings switch as local files. Clear list and Clear recent files and cached documents remove it. Nothing leaves the device.
- **One Recent list, marked.** A link's row shows its host, with a link icon, where a local file's says "This device". Choosing it opens the address again.
- **The whole address is kept,** query included, so signed or parameterised links reopen.

## Scope

**In scope**

- `RecentFile.url` and `RecentDetails.url`: the web platform keeps a link entry by its address, with no file handle
- The web reader records a linked document when the Remember switch is on, and reopens a link entry through its address (`#url=`), with the unsaved-changes guard and error pages the address watcher already has
- A link row's meta line: the host and a link icon, its page count and the page the reader stopped at; never "Choose the file again"
- Start-up resume never fetches an address: a link entry has no handle, so it waits under Continue reading to be pressed
- The question and the palette's preview for an address with no file name
- ADR 0011's amendment, the Remember switch's words, and the comments that say links are never listed

**Out of scope**

- The desktop reader, which has no remote opening
- Thumbnails or cached bytes of a linked document

## Tasks

- [ ] Platform types and the web platform's recent store
- [ ] Recording and reopening in `apps/web/src/recent.tsx`
- [ ] The link row in `RecentList`
- [ ] The question and preview for an address with no file name
- [ ] ADR 0011 amendment, words, docs
- [ ] Tests: the store, the row, e2e (open a link, see it under Recent, reopen it, clear it; nothing kept with the switch off)

## Acceptance criteria

- [ ] After a link opens, the home screen lists it with its host; pressing it opens the address again
- [ ] Clear list, and Clear recent files and cached documents, remove it from the browser's storage
- [ ] With Remember recent files off, nothing about a linked document is stored
- [ ] Reloading the reader never requests a listed address until it is pressed
- [ ] A pasted `https://www.example.com/` asks "Open the page at www.example.com?"

## Risks and open questions

- **Shared computers:** the list shows where someone has been. The Remember switch and Clear list cover it, as for local files.
- **Secrets in addresses:** a signed link's token is kept on the device until cleared, as decided.
