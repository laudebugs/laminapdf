// The reader's Worker (ADR 0011 §1): wrangler.jsonc sends only the open-fonts mirror's two paths
// here (`run_worker_first`); every other request is answered by the static assets without running
// this code. The bucket is read through its binding, so the Worker makes no request of its own.
// The only file that uses the Workers runtime's types (worker/generated/worker-configuration.d.ts,
// from `pnpm run types`).
import { isMirrorPath, serveMirror } from "./open-fonts.ts";

export default {
  fetch(request, env): Promise<Response> {
    if (!isMirrorPath(new URL(request.url).pathname)) return env.ASSETS.fetch(request);
    return serveMirror(request, {
      get: (key, conditions) => env.OPEN_FONTS.get(key, { onlyIf: conditions }),
      head: (key) => env.OPEN_FONTS.head(key),
    });
  },
} satisfies ExportedHandler<Env>;
