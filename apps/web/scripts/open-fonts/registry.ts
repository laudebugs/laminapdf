// What the sync asks of the outside: Fontsource's list of families, npm's download counts and
// registry, and the tarballs. A `Sources` is that, so the plan's tests give it fakes and the real
// run gives it `npmSources`, which only reads public pages: nothing about a person or a document is
// sent, and the requests come from a CI runner.
import { OPEN_LICENCES } from "@laminapdf/fonts/open";

/** One family in Fontsource's list. */
export interface Listing {
  readonly id: string;
  readonly family: string;
  readonly license: string;
}

/** A published version of `@fontsource/<id>`. */
export interface Release {
  readonly version: string;
  readonly integrity: string;
  readonly tarball: string;
}

/** Everything the plan reads from outside. */
export interface Sources {
  listing(): Promise<readonly Listing[]>;
  /** The package's downloads over the last month. */
  downloads(id: string): Promise<number>;
  release(id: string): Promise<Release>;
  tarball(release: Release): Promise<Uint8Array>;
}

/** Whether Fontsource's licence for a family is one the mirror takes. */
export function isOpen(listing: Listing): boolean {
  return OPEN_LICENCES.some((licence) => licence === listing.license);
}

const ATTEMPTS = 4;

/** Each retry waits this much longer than the one before. */
const RETRY_STEP_MS = 2000;

/** `fetch` that tries again after a failure or a 429/5xx, waiting longer each time. */
async function fetchWithRetry(fetcher: typeof fetch, url: string): Promise<Response> {
  let failure = "";
  for (let attempt = 1; attempt <= ATTEMPTS; attempt++) {
    try {
      const response = await fetcher(url);
      if (response.ok) return response;
      failure = `${response.status}`;
      if (response.status !== 429 && response.status < 500) break;
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
    }
    await new Promise((resolve) => setTimeout(resolve, RETRY_STEP_MS * attempt));
  }
  throw new Error(`${url}: ${failure}`);
}

/** Where npm keeps the tarball of `@fontsource/<id>` at `version`. */
export function tarballUrl(id: string, version: string): string {
  return `https://registry.npmjs.org/@fontsource/${id}/-/${id}-${version}.tgz`;
}

/** The real sources: Fontsource's API, and npm's registry and download counts. */
export function npmSources(fetcher: typeof fetch = fetch): Sources {
  const json = async <T>(url: string): Promise<T> => (await fetchWithRetry(fetcher, url)).json() as Promise<T>;
  return {
    listing: () => json<Listing[]>("https://api.fontsource.org/v1/fonts"),
    async downloads(id) {
      const count = await json<{ downloads: number }>(
        `https://api.npmjs.org/downloads/point/last-month/@fontsource/${id}`,
      );
      return count.downloads;
    },
    async release(id) {
      const latest = await json<{ version: string; dist: { integrity: string; tarball: string } }>(
        `https://registry.npmjs.org/@fontsource/${id}/latest`,
      );
      return { version: latest.version, integrity: latest.dist.integrity, tarball: latest.dist.tarball };
    },
    async tarball(release) {
      return new Uint8Array(await (await fetchWithRetry(fetcher, release.tarball)).arrayBuffer());
    },
  };
}

/** `work` over `items`, `limit` at a time, results in the items' order. */
export async function mapLimit<T, R>(items: readonly T[], limit: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array(items.length);
  let next = 0;
  const lane = async (): Promise<void> => {
    for (let at = next++; at < items.length; at = next++) results[at] = await work(items[at] as T);
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, lane));
  return results;
}
