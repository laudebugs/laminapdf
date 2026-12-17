# The address bar kept a link the reader refused to open

When the reader asks about unsaved changes before opening a link and the user chooses Cancel, the open document stays. The address bar kept the new link all the same ([#1132](https://github.com/laudebugs/laminapdf/issues/1132), found in review of #1131).

## What the user saw

With document A open and edited, opening link B through the address (Open recent on a link, Open from URL, or a pasted `#url=`) asked about A's changes. After Cancel, A stayed open but the address bar read `#url=B`. Choosing B again did nothing, because setting the same fragment fires no `hashchange`. A reload opened B instead of A.

## Reproduce it

Open a linked file, edit it, then set the address to another `#url=` and choose Cancel in the unsaved-changes dialog. [`watch.test.ts`](../../../apps/web/src/open/watch.test.ts)'s "keeps the document and names it again in the address when the guard says no to the new link" does the same with the reader's close guard answering no.

## Cause

[`watch.ts`](../../../apps/web/src/open/watch.ts) acts on each change of the fragment. Its `close` and `invalid` branches put the held document's address back when the close guard keeps the document; its `open` branch called `openRemote` and did nothing once the guard refused. Nothing else rewrote the address, because a refused open changes no state, so the watcher's state listener never ran.
