# Resolution: a refused open puts the held document's address back

Once `openRemote` settles, the watcher compares the address the reader holds with the link it was asked to open. When the reader holds something else, and the fragment still names that link, the watcher writes back the held document's address with `replaceState`: its own `#url=` for a linked file, none for a local file. The check on the fragment leaves alone an address the user has changed again while the dialog was open.

## Tests

[`watch.test.ts`](../../../apps/web/src/open/watch.test.ts), "watchFragment opening another link":

- the guard says no: the address names A again, and choosing B a second time asks again;
- the guard lets A go: B opens and stays in the address;
- the guard keeps a local file: the `url` key is removed.

The first and third fail on the old code.

## Left for later

Nothing.
