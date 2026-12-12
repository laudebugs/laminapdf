// Opening a web address the person gave the reader, from the command palette or a pasted link.
// It is opened as a `#url=` link is: the fragment names it, and the address watcher (watch.ts)
// opens it, asks the close guard first when a document with changes is open, and adds the
// history entry. So the address stays in the fragment, which is never sent to our server, and
// the error pages are the ones a shared link gets.

import { fragmentFor } from "./url-fragment.ts";

/** Opens the web address `url` in the reader of `win`. */
export function openAddress(win: { readonly location: { hash: string } }, url: string): void {
  win.location.hash = fragmentFor(url);
}
