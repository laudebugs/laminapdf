// `pnpm --filter @laminapdf/viewer perf [-- --browsers chromium,firefox,webkit] [--quick] [--out <dir>]`:
// the viewer's performance harness. It builds the fixtures (fixtures.ts) and the harness page
// (page/, with Vite, over the built package: run `cargo xtask wasm` first), serves it (serve.ts), runs
// the scenarios (scenarios.ts) in each browser, and Edit mode's (edit-mode.ts) in the built reader
// when `apps/web/dist` holds one (`cargo xtask web build`), and writes `<out>/<browser>.json` and
// `<out>/summary.md` (default out: the repository's target/viewer-perf/). It reports the targets
// it misses and never fails on one (ADR 0018: no wall-clock assertions).

import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { cpus, release, totalmem, type } from "node:os";
import process, { argv } from "node:process";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { firefoxEnv } from "@laminapdf/test-utils/firefox";
import { type BrowserType, chromium, firefox, webkit } from "playwright";
import { build } from "vite";
import { editMode, READER_DIST } from "./edit-mode.ts";
import { ensureFixtures } from "./fixtures.ts";
import { type BrowserResult, historyEntries, type Machine, summary } from "./report.ts";
import { redraws, reload, runScenarios, VIEWPORT } from "./scenarios.ts";
import { serve } from "./serve.ts";
import { transitions } from "./transitions.ts";

const here = (path: string) => new URL(path, import.meta.url);
const BROWSERS: Readonly<Record<string, BrowserType>> = { chromium, firefox, webkit };

const { values } = parseArgs({
  // pnpm passes a `--` before the script's arguments through.
  args: argv.slice(2).filter((arg, i) => !(i === 0 && arg === "--")),
  options: {
    browsers: { type: "string", default: "chromium,firefox,webkit" },
    quick: { type: "boolean", default: false },
    // `--only reload`, `--only redraws`, `--only edit-mode` or `--only transitions`: that scenario
    // alone, printed as JSON (no summary, no history). The view switches (transitions.ts) run only under `--only transitions`.
    only: { type: "string" },
    out: { type: "string", default: fileURLToPath(here("../../../target/viewer-perf/")) },
    // `--no-edit-mode`: leave Edit mode out even when the reader is built (the release gate's runs).
    "edit-mode": { type: "boolean", default: true },
  },
  allowNegative: true,
});
const names = values.browsers.split(",").filter((name) => name !== "");
for (const name of names) if (BROWSERS[name] === undefined) throw new Error(`unknown browser ${name}`);

const fixtures = await ensureFixtures(here(".fixtures/"), { reload: !values.quick });
const dist = fileURLToPath(here(".dist/"));
await build({
  root: fileURLToPath(here("page/")),
  publicDir: fileURLToPath(fixtures),
  logLevel: "warn",
  build: { outDir: dist, emptyOutDir: true, target: "es2022" },
});
const server = await serve(dist);
const { url } = server;

/** The viewer's scenarios `--only` runs alone, besides the built reader's. */
const STANDALONE_SCENARIOS = { reload, redraws } as const;
/** The scenarios over the built reader. */
const READER_SCENARIOS = ["edit-mode", "transitions"];
const ONLY = [...Object.keys(STANDALONE_SCENARIOS), ...READER_SCENARIOS];
if (values.only !== undefined && !ONLY.includes(values.only))
  throw new Error(`--only ${values.only}: only ${ONLY.map((o) => `"${o}"`).join(", ")} are known`);
const readerBuilt = values["edit-mode"] && existsSync(`${READER_DIST}index.html`);
if (values.only !== undefined && READER_SCENARIOS.includes(values.only) && !readerBuilt)
  throw new Error(
    `--only ${values.only} needs the reader's build in ${READER_DIST}: run \`cargo xtask web build\` first`,
  );
const reader = readerBuilt ? await serve(READER_DIST) : null;
if (reader === null && values["edit-mode"]) {
  console.log(`viewer perf: no reader in ${READER_DIST}, so Edit mode isn't measured`);
}

const machine: Machine = {
  cpu: cpus()[0]?.model.trim() ?? "unknown CPU",
  cores: cpus().length,
  memoryBytes: totalmem(),
  os: `${type()} ${release()}`,
};
mkdirSync(values.out, { recursive: true });
const results: BrowserResult[] = [];
try {
  for (const name of names) {
    const launcher = BROWSERS[name];
    if (launcher === undefined) continue;
    // Chromium rounds `performance.memory` unless asked for precise figures.
    const options =
      name === "firefox"
        ? { env: firefoxEnv(here("../")) }
        : name === "chromium"
          ? { args: ["--enable-precise-memory-info"] }
          : {};
    const browser = await launcher.launch(options);
    try {
      console.log(`viewer perf: ${name} ${browser.version()}`);
      const standalone =
        values.only === undefined ? undefined : STANDALONE_SCENARIOS[values.only as keyof typeof STANDALONE_SCENARIOS];
      if (standalone !== undefined) {
        const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1 });
        console.log(JSON.stringify(await standalone(context, url, values.quick), null, 2));
        await context.close();
        continue;
      }
      if (values.only === "transitions" && reader !== null) {
        console.log(JSON.stringify(await transitions(browser, reader.url, fixtures), null, 2));
        continue;
      }
      const editModeResult = reader === null ? null : await editMode(browser, reader.url, fixtures);
      if (values.only === "edit-mode") {
        console.log(JSON.stringify(editModeResult, null, 2));
        continue;
      }
      const measured = await runScenarios(browser, name, url, values.quick);
      const result: BrowserResult = {
        browser: name,
        version: browser.version(),
        quick: values.quick,
        machine,
        ...measured,
        editMode: editModeResult,
      };
      results.push(result);
      const json = { ...result, history: historyEntries(result) };
      writeFileSync(`${values.out}/${name}.json`, `${JSON.stringify(json, null, 2)}\n`);
    } finally {
      await browser.close();
    }
  }
} finally {
  await server.close();
  await reader?.close();
}
if (values.only !== undefined) process.exit(0);
const report = summary(results);
writeFileSync(`${values.out}/summary.md`, report);
console.log(report);
