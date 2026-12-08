// The React Compiler's check over a package's own sources: each package's test lists the files its
// build compiles and asserts that the compiler gave up on none of them.

import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { transformAsync } from "@babel/core";
import reactCompiler from "babel-plugin-react-compiler";

/** The TypeScript sources under the folder `folder` names, each as a path relative to `base`. */
export function sourcesIn(base: URL, folder: string): string[] {
  return readdirSync(new URL(`${folder}/`, base), { recursive: true, encoding: "utf8" })
    .filter((name) => /\.tsx?$/.test(name) && !name.endsWith(".d.ts"))
    .map((name) => `${folder}/${name}`)
    .sort();
}

/** How far into a function its "use no memo" directive may be, in lines from its first. */
const DIRECTIVE_WITHIN_LINES = 6;

/** A compiler event: what happened to one function, where it starts, and why when it gave up. */
interface CompilerEvent {
  kind: string;
  fnLoc?: { start: { line: number }; end: { line: number } } | null;
  detail?: unknown;
}

/**
 * The functions in `path` (relative to `base`) the compiler gave up on, unless they opt out with
 * "use no memo" and say why, as the overlays' latest-value refs do (the compiler still checks
 * opted-out functions).
 */
export async function compilerBailOuts(base: URL, path: string): Promise<string[]> {
  const file = new URL(path, base);
  const text = readFileSync(file, "utf8");
  const lines = text.split("\n");
  const events: CompilerEvent[] = [];
  const logger = { logEvent: (_: string, event: CompilerEvent) => events.push(event) };
  await transformAsync(text, {
    filename: fileURLToPath(file),
    babelrc: false,
    configFile: false,
    parserOpts: { plugins: ["typescript", "jsx"] },
    plugins: [[reactCompiler, { logger }]],
  });
  // The directive opens the function's body: within its first lines, and inside the function.
  const optedOut = ({ start, end }: { start: { line: number }; end: { line: number } }) =>
    lines
      .slice(start.line - 1, Math.min(start.line + DIRECTIVE_WITHIN_LINES, end.line))
      .some((l) => l.trim() === '"use no memo";');
  return events
    .filter((event) => event.kind === "CompileError" || event.kind === "PipelineError")
    .filter((event) => event.fnLoc == null || !optedOut(event.fnLoc))
    .map((event) => `line ${event.fnLoc?.start.line ?? "?"}: ${JSON.stringify(event.detail).slice(0, 300)}`);
}
