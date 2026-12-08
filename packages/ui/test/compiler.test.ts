import { readdirSync, readFileSync } from "node:fs";
import { transformAsync } from "@babel/core";
import reactCompiler from "babel-plugin-react-compiler";
import { describe, expect, it } from "vitest";

/** The TypeScript sources under `folder` (from this package), each as a path from this package. */
function sourcesIn(folder: string): string[] {
  return readdirSync(new URL(`../${folder}/`, import.meta.url), { recursive: true, encoding: "utf8" })
    .filter((name) => /\.tsx?$/.test(name) && !name.endsWith(".d.ts"))
    .map((name) => `${folder}/${name}`)
    .sort();
}

/**
 * Every source file the demo's build compiles (components, overlays, the reader, hooks); and what
 * the apps' builds compile of Edit mode: its package, and the web reader's root and edit session,
 * which choose what an edit draws again (round E19).
 */
const sources = [
  ...sourcesIn("src"),
  ...sourcesIn("../content/src"),
  "../../apps/web/src/app.tsx",
  "../../apps/web/src/editing.tsx",
  "../../apps/web/src/editing-runtime.tsx",
  "../../apps/web/src/edit-menu.ts",
  "../../apps/web/src/edit-tools.tsx",
  "../../apps/web/src/content/mode.tsx",
];

/** A compiler event: what happened to one function, where it starts, and why when it gave up. */
interface CompilerEvent {
  kind: string;
  fnLoc?: { start: { line: number }; end: { line: number } } | null;
  detail?: unknown;
}

/**
 * The functions in `path` the compiler gave up on, unless they opt out with "use no memo" and say
 * why, as the overlays' latest-value refs do (the compiler still checks opted-out functions).
 */
async function bailOuts(path: string): Promise<string[]> {
  const text = readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
  const lines = text.split("\n");
  const events: CompilerEvent[] = [];
  const logger = { logEvent: (_: string, event: CompilerEvent) => events.push(event) };
  await transformAsync(text, {
    filename: path,
    babelrc: false,
    configFile: false,
    parserOpts: { plugins: ["typescript", "jsx"] },
    plugins: [[reactCompiler, { logger }]],
  });
  // The directive opens the function's body: within its first lines, and inside the function.
  const optedOut = ({ start, end }: { start: { line: number }; end: { line: number } }) =>
    lines.slice(start.line - 1, Math.min(start.line + 6, end.line)).some((l) => l.trim() === '"use no memo";');
  return events
    .filter((event) => event.kind === "CompileError" || event.kind === "PipelineError")
    .filter((event) => event.fnLoc == null || !optedOut(event.fnLoc))
    .map((event) => `line ${event.fnLoc?.start.line ?? "?"}: ${JSON.stringify(event.detail).slice(0, 300)}`);
}

describe("the React Compiler", () => {
  it.each(sources)("compiles every component in %s, or it opts out and says why", async (path) => {
    expect(await bailOuts(path)).toEqual([]);
  });
});
