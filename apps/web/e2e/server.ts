// The e2e suite's server: `wrangler dev --local` over the built dist/ (@laminapdf/test-utils'
// wranglerDevSetup, over HTTPS). Its address reaches the tests through Vitest's `provide`
// (inject("origin")). A default export because Vitest reads one.
//
// The reader's Worker serves the open fonts from an R2 bucket, which the build doesn't hold: the
// bucket on this machine is filled first with the installed Noto Sans family and an index of it,
// the font the tests' files are set in (scripts/open-fonts/fixture.ts).
import { wranglerDevSetup } from "@laminapdf/test-utils/wrangler-dev";
import type { TestProject } from "vitest/node";
import { seed } from "../scripts/open-fonts/fixture.ts";
import { localStore } from "../scripts/open-fonts/local-store.ts";

const serve = wranglerDevSetup(
  new URL("../", import.meta.url),
  "dist/index.html",
  "apps/web/dist/ is missing: run `pnpm --filter @laminapdf/web build` first",
);

export default async function setup(project: TestProject): Promise<() => void> {
  const { store, dispose } = await localStore();
  try {
    await seed(store, ["noto-sans"]);
  } finally {
    await dispose();
  }
  return serve(project);
}
