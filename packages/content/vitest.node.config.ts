import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// Node: the geometry, ops, text runs and page marks are plain functions over the viewer's types,
// so they run without a browser. @laminapdf/comment is read from its sources, as the web app's
// tests read it: its `dist/` needs the viewer and the SDK built, which the fast lane's TypeScript
// job doesn't do. A default export because Vitest reads one.
export default defineConfig({
  resolve: {
    alias: [
      {
        find: /^@laminapdf\/comment\/(.*)$/,
        replacement: `${fileURLToPath(new URL("../comment/src", import.meta.url))}/$1`,
      },
    ],
  },
  // The browser tests are vitest.browser.config.ts's.
  test: { environment: "node", include: ["test/**/*.test.ts"], exclude: ["test/browser/**"] },
});
