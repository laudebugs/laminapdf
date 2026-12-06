import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// The app's pure modules in Node (src/**/*.test.ts) and the build's own checks (test/). The app in
// browsers is vitest.e2e.config.ts. @laminapdf/comment and @laminapdf/content are read from their sources (the alias leaves the extension to Vite: it holds .ts and .tsx), as its `dist/`
// needs the viewer and the SDK built, which the fast lane's TypeScript job doesn't do.
// A default export because Vitest reads one.
export default defineConfig({
  resolve: {
    alias: [
      {
        find: /^@laminapdf\/content\/(.*)$/,
        replacement: `${fileURLToPath(new URL("../../packages/content/src", import.meta.url))}/$1`,
      },
      {
        find: /^@laminapdf\/comment\/(.*)$/,
        replacement: `${fileURLToPath(new URL("../../packages/comment/src", import.meta.url))}/$1`,
      },
    ],
  },
  test: { environment: "node", include: ["src/**/*.test.ts", "test/**/*.test.ts"] },
});
