import { compilerBailOuts } from "@laminapdf/test-utils/react-compiler";
import { describe, expect, it } from "vitest";

const base = new URL("../", import.meta.url);

/** The window's edit session: it chooses what an edit renders again, as the web reader's does. */
const sources = ["src/editing.tsx"];

describe("the React Compiler", () => {
  it.each(sources)("compiles every component in %s, or it opts out and says why", async (path) => {
    expect(await compilerBailOuts(base, path)).toEqual([]);
  });
});
