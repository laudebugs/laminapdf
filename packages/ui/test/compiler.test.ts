import { compilerBailOuts, sourcesIn } from "@laminapdf/test-utils/react-compiler";
import { describe, expect, it } from "vitest";

const base = new URL("../", import.meta.url);

/** Every source file the demo's build compiles: components, overlays, the reader, hooks. */
const sources = sourcesIn(base, "src");

describe("the React Compiler", () => {
  it.each(sources)("compiles every component in %s, or it opts out and says why", async (path) => {
    expect(await compilerBailOuts(base, path)).toEqual([]);
  });
});
