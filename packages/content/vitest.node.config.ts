import { defineConfig } from "vitest/config";

// Node: the geometry, ops, text runs and page marks are plain functions over the viewer's types,
// so they run without a browser. A default export because Vitest reads one.
export default defineConfig({
  test: { environment: "node", include: ["test/**/*.test.ts"] },
});
