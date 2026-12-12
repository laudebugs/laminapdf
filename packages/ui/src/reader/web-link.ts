// Web addresses the reader is handed: a link pasted on the home screen, the palette's address, the
// name a remote file shows. Opening one makes a request to its site, so what counts as a link is
// kept narrow here and the person is asked before it goes anywhere.

/** A pasted web link: its address as written, and whether it is `https:` (an `http:` link is refused, with `https:` offered). */
export interface WebLink {
  readonly url: string;
  readonly secure: boolean;
}

/**
 * The link `text` is on its own: one `https:` or `http:` address, once trimmed. Ordinary text, a
 * sentence that holds a link, and any other kind of address (`javascript:`, `data:`, `file:`)
 * are not links, so pasting them does nothing here.
 */
export function linkIn(text: string): WebLink | undefined {
  const url = text.trim();
  if (url === "" || /\s/.test(url)) return undefined;
  try {
    const { protocol } = new URL(url);
    if (protocol === "https:" || protocol === "http:") return { url, secure: protocol === "https:" };
  } catch {
    // Not an address at all.
  }
  return undefined;
}

/** `url` with `https:` in place of `http:`. */
export function secured(url: string): string {
  return url.replace(/^http:/i, "https:");
}

/** The file name a remote address shows: its last path segment, else its host. */
export function remoteName(url: string): string {
  const { pathname, hostname } = new URL(url);
  const last = pathname
    .split("/")
    .filter((part) => part !== "")
    .at(-1);
  if (last === undefined) return hostname;
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}
