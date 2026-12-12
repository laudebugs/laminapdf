// Web addresses the reader is handed: a link pasted on the home screen, the palette's address, the
// name a remote file shows. Opening one sends a request to its site, so only plain `https:` and
// `http:` addresses count as links here, and the drop zone asks before it opens one.

/** The longest address taken as a link: browsers cap theirs near here, and a longer paste is not one. */
const MAX_LINK = 2048;

/** A pasted web link: its address as written, and whether it is `https:` (an `http:` link is refused, with `https:` offered). */
export interface WebLink {
  readonly url: string;
  readonly secure: boolean;
}

/**
 * The link `text` holds when it is only a link: one `https:` or `http:` address, once trimmed.
 * Otherwise `undefined`: ordinary text, a sentence that holds a link and any other kind of
 * address (`javascript:`, `data:`, `file:`) are not links, so pasting them does nothing here.
 */
export function linkIn(text: string): WebLink | undefined {
  const url = text.trim();
  if (url === "" || url.length > MAX_LINK || /\s/.test(url)) return undefined;
  try {
    const { protocol, username, password } = new URL(url);
    // `fetch` refuses an address with a name or password in it, so it is no link to offer.
    if (username !== "" || password !== "") return undefined;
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
  return fileNameIn(url) ?? new URL(url).hostname;
}

/** The file name an address names, its last path segment; undefined when it names only a site (`https://example.com/`). */
export function fileNameIn(url: string): string | undefined {
  const last = new URL(url).pathname
    .split("/")
    .filter((part) => part !== "")
    .at(-1);
  if (last === undefined) return undefined;
  try {
    return plain(decodeURIComponent(last));
  } catch {
    return plain(last);
  }
}

/** `name` without control and direction-changing characters, which could make a name read as another. */
function plain(name: string): string {
  return name.replace(/[\p{Cc}\p{Cf}]/gu, "");
}
