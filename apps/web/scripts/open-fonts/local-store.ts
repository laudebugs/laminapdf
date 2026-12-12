// The mirror's bucket on this machine: Wrangler's local R2, the one `wrangler dev --local` serves the
// OPEN_FONTS binding from. The e2e suite fills it with a fixture family before it starts the
// reader's server, and a developer can fill it with `cli.ts seed`.
import { fileURLToPath } from "node:url";
import { getPlatformProxy } from "wrangler";
import type { ObjectStore } from "./s3.ts";

/** The reader's wrangler.jsonc, whose OPEN_FONTS binding names the bucket. */
const CONFIG = fileURLToPath(new URL("../../wrangler.jsonc", import.meta.url));

/** The two calls of an R2 bucket binding that the store uses; this project's types don't include the Workers runtime's. */
interface LocalBucket {
  head(key: string): Promise<unknown>;
  put(key: string, value: Uint8Array, options: { httpMetadata: { contentType: string } }): Promise<unknown>;
}

/** The local bucket as an {@link ObjectStore}, and how to let go of it. */
export async function localStore(): Promise<{ store: ObjectStore; dispose: () => Promise<void> }> {
  const { env, dispose } = await getPlatformProxy<{ OPEN_FONTS: LocalBucket }>({ configPath: CONFIG });
  const store: ObjectStore = {
    has: async (key) => (await env.OPEN_FONTS.head(key)) !== null,
    put: async (key, bytes, contentType) => {
      await env.OPEN_FONTS.put(key, bytes, { httpMetadata: { contentType } });
    },
  };
  return { store, dispose };
}
