# The palette hid Open recent on Firefox and Safari, though links reopen there

Since #1131, a document opened from a web address is listed under Recent and reopens by its address in every browser. On Firefox and Safari, its row on the home screen reopened it, but the command palette had no Open recent ([#1133](https://github.com/laudebugs/laminapdf/issues/1133), found in review of #1131).

## What the user saw

Open a link in Firefox or Safari, close it, and search the palette for "Open recent": nothing matches. The same link reopens from its row on the home screen.

## Reproduce it

In Firefox, open `/#url=` with any PDF link, close the document with the ×, and open the palette. [`remote.e2e.test.ts`](../../../apps/web/e2e/remote.e2e.test.ts)'s "reopens a closed link from the palette's Open recent, in every browser" does this.

## Cause

`file.open-recent` in [`reader-commands.ts`](../../../packages/ui/src/commands/reader-commands.ts) required the `canReopenRecent` capability, which only Chromium has, because only Chromium keeps file handles. The gate predates link entries, which need no handle. The web shell's handler also picked the newest entry with no regard for how it reopens, so in a browser without handles it would have opened the file picker for a local entry.
