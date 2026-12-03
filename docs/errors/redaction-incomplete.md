# `redaction-incomplete`

- Type: error
- Kind: `unsupported` (the file holds something this version can't do yet)

## What happened

Applying redactions met something on a marked page that it can't remove safely, so it removed nothing. The document is as it was, and nothing is saved.

## Why

A redaction removes what is under a mark, never only hides it, and it fails rather than remove less. The message names the page (counted from 0) and what stopped it. That can be text whose font can't say where its glyphs are drawn, text outside a text object, text that clips what follows it, or content that can't be parsed.

It can also be a form drawn on the page that can't be copied into it without changing how the page looks, such as a transparency group drawn with transparency or a form tagged for accessibility. Text placed by a transformation of its own after the removed text stops it too, as does the original of something it replaced that the file still reaches from somewhere applying can't change. The message never holds the page's text.

## How to fix

Report the file. Meanwhile, the other pages' marks can still be applied: delete or reject the marks on the page the message names, apply the rest, and redact that page another way.

## Example

Applying a mark drawn over a letterhead that the page draws from a transparency group drawn half transparent.

## Data fields

None. The `location`'s `page_index` is the page; the reason is in the message.

## For contributors

The decisions and todos behind this code:

- [E12a](../plans/editor/e12-redaction.md): the plan, §3.1 and §3.3
- [E12c](../todos/done/E12c-apply-content-removal.md): applying the marks to the page content
- [E12g](../todos/done/E12g-draw-graph-and-copy-on-write.md): copying forms into the page, and the draw graph
