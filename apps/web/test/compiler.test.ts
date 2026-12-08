import { compilerBailOuts } from "@laminapdf/test-utils/react-compiler";
import { describe, expect, it } from "vitest";

const base = new URL("../", import.meta.url);

/** The reader's root, its edit session and Edit mode: they choose what an edit draws again. */
const sources = [
  "src/app.tsx",
  "src/editing.tsx",
  "src/editing-runtime.tsx",
  "src/edit-menu.ts",
  "src/edit-tools.tsx",
  "src/content/mode.tsx",
];

describe("the React Compiler", () => {
  it.each(sources)("compiles every component in %s, or it opts out and says why", async (path) => {
    expect(await compilerBailOuts(base, path)).toEqual([]);
  });
});
