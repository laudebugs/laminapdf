# Resolution: a refused open puts the held document's address back

Once `openRemote` settles, the watcher compares the address the reader holds with the link it was asked to open. When the reader holds something else, the watcher writes back the held document's address with `replaceState`. A linked file gets its own `#url=`; a local file gets none. It drops the `page` or `nameddest` the refused link asked for, which belong to that link, not to the open document.

Only the latest change of the address may write it back. The watcher counts each `hashchange` and `popstate`, and an answer from the close guard for an older one is ignored. A second change while the dialog shows, such as Back firing both events, makes the guard answer the first "stay"; without the count, that answer would put the open document's address over the second change. The rule now covers the close and unusable-link paths too, which wrote the address back the same way.

## Tests

[`watch.test.ts`](../../../apps/web/src/open/watch.test.ts), "watchFragment opening another link":

- the guard says no: the address names A again, and choosing B a second time asks again;
- the guard says no to `#url=B&page=40`: the address is A's link, with no page;
- the reader's state changes while the guard asks: the address still names A after Cancel;
- a second change while the dialog shows: the guard's "stay" for the first leaves the second's address alone;
- the guard lets A go: B opens and stays in the address;
- the guard keeps a local file: the `url` key is removed.

The first three cases and the last fail on the old code; the fourth fails on a restore without the count.

## Left for later

Back or Forward to an entry naming another link, then Cancel, rewrites that history entry with the open document's address, so the other link's entry is lost. A refused close by Back or Forward does the same. Both would need the watcher to step back through history instead of rewriting the entry.
