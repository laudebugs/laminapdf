# Resolution: a refused open puts the held document's address back

Once `openRemote` settles, the watcher compares the address the reader holds with the link it was asked to open. When the reader holds something else, the watcher writes back the held document's address with `replaceState`: its own `#url=` for a linked file, none for a local file. It drops the `page` or `nameddest` the refused link asked for, which belong to that link, not to the open document. An address the user has changed to another link while the dialog was open is left to that change. An address with no link is still restored, because the watcher's own state listener takes a link the reader doesn't hold out of the address, and the reader's state can change while the dialog waits.

## Tests

[`watch.test.ts`](../../../apps/web/src/open/watch.test.ts), "watchFragment opening another link":

- the guard says no: the address names A again, and choosing B a second time asks again;
- the guard says no to `#url=B&page=40`: the address is A's link, with no page;
- the reader's state changes while the guard asks: the address still names A after Cancel;
- the guard lets A go: B opens and stays in the address;
- the guard keeps a local file: the `url` key is removed.

The first, second, third and fifth fail on the old code.

## Left for later

Back or Forward to an entry naming another link, then Cancel, rewrites that history entry with the open document's address, so the other link's entry is lost. A refused close by Back or Forward does the same. Both would need the watcher to step back through history instead of rewriting the entry.
