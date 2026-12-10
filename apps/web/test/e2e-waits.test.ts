// How the reader's e2e suite may wait. An event wait goes through `started` (e2e/reader.ts), so a
// try that fails before awaiting it can't fail the job half a minute later (#1077). A fixed sleep,
// Playwright's or a promise around setTimeout, is allowed only where nothing can be polled for, and
// the comment just above it says so.

import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const E2E = new URL("../e2e/", import.meta.url);

/** Each of the suite's TypeScript files with its lines. */
const files = readdirSync(E2E)
  .filter((name) => name.endsWith(".ts"))
  .map((name) => ({ name, lines: readFileSync(new URL(name, E2E), "utf8").split("\n") }));

/** The comment lines just above line `index`, joined. */
function commentAbove(lines: readonly string[], index: number): string {
  const above: string[] = [];
  for (let i = index - 1; i >= 0 && lines[i]?.trim().startsWith("//"); i--) above.unshift(lines[i] ?? "");
  return above.join(" ");
}

describe("the reader's e2e waits", () => {
  it("start every event wait through `started`", () => {
    const bare = files.flatMap(({ name, lines }) =>
      lines.flatMap((line, i) =>
        // `started(` on the line, or ending the one before when the call is wrapped.
        /\.waitForEvent\(/.test(line) && !/started\(/.test(line) && !/started\($/.test(lines[i - 1] ?? "")
          ? [`${name}:${i + 1}`]
          : [],
      ),
    );
    expect(bare).toEqual([]);
  });

  it("sleep only where the comment above says why nothing can be polled for", () => {
    const unexplained = files.flatMap(({ name, lines }) =>
      lines.flatMap((line, i) =>
        /waitForTimeout\(|setTimeout\(resolve/.test(line) && !/fixed wait/i.test(commentAbove(lines, i))
          ? [`${name}:${i + 1}`]
          : [],
      ),
    );
    expect(unexplained).toEqual([]);
  });
});
