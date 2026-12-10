import { E2E_EXPECT } from "@laminapdf/test-utils/e2e-browser";
import { retryOnceAndReport } from "@laminapdf/test-utils/flaky";
import { defineConfig } from "vitest/config";

// The reader in a real browser against `wrangler dev`, which serves dist/ as production does (assets
// and _headers): build first. LAMINA_PDF_E2E_BROWSER picks chromium (default), firefox or webkit;
// `cargo xtask pdf-runtimes <browser>` runs it for each. A default export because Vitest reads one.
export default defineConfig({
  test: {
    ...retryOnceAndReport(),
    environment: "node",
    expect: E2E_EXPECT,
    include: ["e2e/*.e2e.test.ts"],
    globalSetup: ["e2e/server.ts"],
    testTimeout: 60_000,
    hookTimeout: 120_000,
    // Each file launches its own browser, and all share one server. Two at a time, because the
    // WebKit leg's Mac runner has only three cores.
    maxWorkers: 2,
  },
});
