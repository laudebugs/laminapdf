import { compilerBailOuts, sourcesIn } from "@laminapdf/test-utils/react-compiler";
import { describe, expect, it } from "vitest";

const base = new URL("../", import.meta.url);

/** Edit mode's sources, which the apps' builds compile: what an edit draws again depends on them. */
const sources = sourcesIn(base, "src");

describe("the React Compiler", () => {
  it.each(sources)("compiles every component in %s, or it opts out and says why", async (path) => {
    expect(await compilerBailOuts(base, path)).toEqual([]);
  });
});
