// The open-fonts mirror's answers (ADR 0011 §1): `GET|HEAD /open-fonts.json` and
// `/open-fonts/<family>-<version>/<file>` are read from the bucket the Worker is bound to, and
// nothing else is: a path under /open-fonts/ the bucket doesn't hold is a 404, never the app's
// fallback page. The Worker is the only code that runs for a request, so it sets the response
// headers itself: `_headers` doesn't apply to a Worker's responses.
//
// This file imports nothing, so a deploy job can bundle it from a sparse checkout. The index's path
// is `OPEN_FONTS_INDEX` in @laminapdf/fonts, and the headers are public/_headers' `/*` rules;
// test/worker-open-fonts.test.ts checks that both match.

/** The index's path on the reader's origin. */
export const INDEX_PATH = "/open-fonts.json";

/** The folder every mirrored file is under. */
export const FILES_PATH = "/open-fonts/";

/**
 * A file's path: a folder named for its family and the package's version (`inter-5.2.8`), then a
 * file of that folder (`inter-latin-400-normal.woff`, `LICENSE.txt`). No `/` or `%` can occur in
 * either part, so a path can't reach another key.
 */
const FILE_PATH = /^\/open-fonts\/[a-z0-9][a-z0-9.+-]*\/[A-Za-z0-9][A-Za-z0-9.-]*\.(woff|txt)$/;

/**
 * The headers every response carries: ADR 0011 §4's, exactly as public/_headers sets them for
 * every path. No `Access-Control-Allow-Origin`: with `Cross-Origin-Resource-Policy: same-origin`,
 * other sites can't use these files in their pages.
 */
export const SECURITY_HEADERS: Readonly<Record<string, string>> = {
  "Content-Security-Policy":
    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob: data:; font-src 'self'; connect-src 'self' https:; worker-src 'self'; manifest-src 'self'; frame-src 'self'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; object-src 'none'; upgrade-insecure-requests",
  "Referrer-Policy": "no-referrer",
  "Permissions-Policy":
    "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), hid=(), bluetooth=(), browsing-topics=(), clipboard-read=(), clipboard-write=(self)",
  "Strict-Transport-Security": "max-age=63072000; includeSubDomains",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "SAMEORIGIN",
  "Cross-Origin-Resource-Policy": "same-origin",
};

/** What a file's folder names never change: the package's version is in it. */
const FILE_CACHE = "public, max-age=31536000, immutable";

/** The index changes when the sync does, so it is revalidated on every load, as the app's own pages are. */
const INDEX_CACHE = "public, max-age=0, must-revalidate";

/** What the Worker reads from the bucket. */
export interface StoredFont {
  /** The object's entity tag, quoted: `"abc123"`. */
  readonly httpEtag: string;
  /** Its bytes; absent when a conditional read found the caller's copy current. */
  readonly body?: ReadableStream;
}

/** The bucket, as the handler reads it. */
export interface FontStore {
  /** The object at `key`, or `null`; `conditions` are the request's headers, whose `If-None-Match` can make the read a 304. */
  get(key: string, conditions: Headers): Promise<StoredFont | null>;
  /** The object at `key` without its bytes, or `null`. */
  head(key: string): Promise<StoredFont | null>;
}

/** Whether `path` is the mirror's: the index, or anything under the files' folder. */
export function isMirrorPath(path: string): boolean {
  return path === INDEX_PATH || path.startsWith(FILES_PATH);
}

/** A response with no body worth caching: an error, as plain text. */
function refusal(status: number, text: string, extra: Record<string, string> = {}): Response {
  const headers = {
    ...SECURITY_HEADERS,
    "Cache-Control": "no-store",
    "Content-Type": "text/plain; charset=utf-8",
    ...extra,
  };
  return new Response(`${text}\n`, { status, headers });
}

/** The content type of the file at `path`: the one the sync stores it with (`typeOfKey` in scripts/open-fonts/upload.ts; a test pins them). */
function typeOf(path: string): string {
  if (path === INDEX_PATH) return "application/json; charset=utf-8";
  return path.endsWith(".woff") ? "font/woff" : "text/plain; charset=utf-8";
}

/**
 * Answers a request for the mirror: 200 with the object (or its headers alone for a `HEAD`), 304 when
 * the caller's copy is current, 404 for a path the bucket doesn't hold, 405 for any method but `GET`
 * and `HEAD`, and 503 when the bucket fails. Call it for a path {@link isMirrorPath} accepts.
 */
export async function serveMirror(request: Request, store: FontStore): Promise<Response> {
  if (request.method !== "GET" && request.method !== "HEAD") {
    return refusal(405, "Method not allowed", { Allow: "GET, HEAD" });
  }
  const { pathname } = new URL(request.url);
  if (pathname !== INDEX_PATH && !FILE_PATH.test(pathname)) return refusal(404, "Not found");
  const key = pathname.slice(1);
  let found: StoredFont | null;
  try {
    found = request.method === "HEAD" ? await store.head(key) : await store.get(key, request.headers);
  } catch {
    // The bucket's own error can name a key or a request, so it is not passed on.
    return refusal(503, "The font store is unavailable");
  }
  if (found === null) return refusal(404, "Not found");
  const headers = {
    ...SECURITY_HEADERS,
    "Cache-Control": pathname === INDEX_PATH ? INDEX_CACHE : FILE_CACHE,
    "Content-Type": typeOf(pathname),
    ETag: found.httpEtag,
  };
  if (request.method === "HEAD") return new Response(null, { status: 200, headers });
  // A read made with the caller's `If-None-Match` that found its copy current comes back with no body.
  const callersCopyIsCurrent = found.body === undefined;
  return new Response(found.body ?? null, { status: callersCopyIsCurrent ? 304 : 200, headers });
}
